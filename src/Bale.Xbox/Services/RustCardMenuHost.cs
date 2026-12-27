using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// Target card for <see cref="RustCardMenuHost"/>: entries, anchor rect, optimistic update and rollback, and what the page
/// does once the server took the write.
/// </summary>
internal sealed record RustCardTarget(
    string ContentId,
    ItemFlags Flags,
    IReadOnlyList<CardMenuEntry> Entries,
    Action<ItemFlags, CardAction> Apply,
    Action Restore,
    Rect? Anchor,
    Func<CancellationToken, Task<ItemFlags>>? FetchFlags = null,
    Func<ItemFlags, IReadOnlyList<CardMenuEntry>>? EntriesForFlags = null,
    Action<CardAction>? Written = null)
{
    /// <summary>What the page does once the menu is open; null for most.</summary>
    internal Action? Opened { get; private init; }

    /// <summary>The page itself does what was chosen, and the host nothing but closing the menu; null: the host writes the flag.</summary>
    internal Action<CardAction>? Chosen { get; private init; }

    /// <summary>The menu of a page that does itself what its rows say.</summary>
    internal static RustCardTarget OfPage(PageCardMenu menu, Action opened, Action<CardAction> chosen, Rect? anchor) =>
        new(menu.ContentId, new ItemFlags(false, false, false), menu.Entries, (_, _) => { }, () => { }, anchor) { Opened = opened, Chosen = chosen };
}

/// <summary>
/// Shared Menu/Application/hold-Select card menu host for Rust pages (<see cref="RustAppPage"/>,
/// <see cref="RustDetailPage"/>). Draws with the Rust menu
/// panel (<see cref="RustPanel"/>) anchored to the focused Rust card, with optimistic writes and rollback.
/// </summary>
internal sealed class RustCardMenuHost
{
    private static RustCardMenuHost? _active;

    private readonly Page _page;
    private readonly Control _host;
    private readonly Func<RustUi?> _rust;
    private readonly Func<RustCardTarget?> _focused;
    // The key-up after the menu closed (Back, Menu or the row's Select) belongs to the menu, not the page.
    private long _closedAt; // 0: none
    private readonly CardActionMenu _menu = new();
    private readonly DispatcherTimer _hold = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private readonly HashSet<string> _pending = new(StringComparer.Ordinal);
    private OverlayMenuPanel? _shellPanel;
    private RustCardTarget? _target;
    private CancellationTokenSource? _opening;
    private VirtualKey? _heldKey;
    private bool _longPress;
    private int _generation;

    internal RustCardMenuHost(Page page, Grid root, Control host, Func<RustUi?> rust,
        Func<RustCardTarget?> focused)
    {
        _page = page;
        _host = host;
        _rust = rust;
        _focused = focused;
        root.Children.Add(_menu);
        page.PreviewKeyDown += OnMenuKeyDown;
        page.PreviewKeyUp += OnMenuKeyUp;
        page.Unloaded += (_, _) =>
        {
            CancelPress();
            Close(restore: false);
            _menu.ClearStatus();
        };
        _hold.Tick += (_, _) =>
        {
            _hold.Stop();
            if (_heldKey is null) return;
            _longPress = true;
            _ = OpenAsync();
        };
        _menu.Dismissed += () => Close();
        _menu.Chosen += OnChosen;
    }

    internal bool IsOpen => _menu.IsOpen || _opening is not null;

    /// <summary>Says in the menu's place that what was chosen failed.</summary>
    internal void ShowStatus(string text) => _menu.ShowStatus(text);

    internal static bool CloseActive() => _active?.Close() == true;

    /// <summary>Call before forwarding a key down to Rust: Menu opens the card menu; Select waits 500 ms for a hold.</summary>
    internal bool KeyDown(KeyRoutedEventArgs e)
    {
        if (_heldKey == e.OriginalKey)
        {
            e.Handled = true;
            return true;
        }
        var menu = e.OriginalKey is VirtualKey.GamepadMenu or VirtualKey.Application;
        var select = e.OriginalKey is VirtualKey.GamepadA or VirtualKey.Enter or VirtualKey.Space && !e.KeyStatus.WasKeyDown;
        // The card comes last: a grid asks Rust for it.
        if (!menu && !select || IsOpen || _focused() is null) return false;
        e.Handled = true;
        if (menu)
        {
            if (!e.KeyStatus.WasKeyDown) _ = OpenAsync();
            return true;
        }
        _heldKey = e.OriginalKey;
        _longPress = false;
        _hold.Start();
        return true;
    }

    /// <summary>Call before forwarding a key up to Rust: a short Select replays down+up to Rust; a hold stays swallowed.</summary>
    internal bool KeyUp(KeyRoutedEventArgs e)
    {
        if (SwallowClosingKeyUp(e)) return true;
        if (_heldKey != e.OriginalKey) return false;
        e.Handled = true;
        _hold.Stop();
        _heldKey = null;
        if (_longPress || _rust() is not { } rust) return true;
        rust.Key(e.OriginalKey, down: true, repeat: false);
        rust.Key(e.OriginalKey, down: false, repeat: false);
        return true;
    }

    private bool SwallowClosingKeyUp(KeyRoutedEventArgs e)
    {
        if (_closedAt == 0 || Environment.TickCount64 - _closedAt > 1000) return false;
        if (e.OriginalKey is not (VirtualKey.Escape or VirtualKey.Back or VirtualKey.GamepadB or VirtualKey.GamepadMenu
            or VirtualKey.Application or VirtualKey.GamepadA or VirtualKey.Enter or VirtualKey.Space)) return false;
        _closedAt = 0;
        e.Handled = true;
        return true;
    }

    private void CancelPress()
    {
        _hold.Stop();
        _heldKey = null;
        _longPress = false;
    }

    private async Task OpenAsync()
    {
        if (IsOpen || Session.Client is not { } client || _focused() is not { } target
            || _pending.Contains(target.ContentId)) return;
        CloseActive();
        var generation = ++_generation;
        var profile = client.ProfileId;
        var opening = _opening = new CancellationTokenSource();
        _active = this;
        try
        {
            var flags = target.Flags;
            var entries = target.Entries;
            if (target.FetchFlags is { } fetch)
            {
                flags = await fetch(opening.Token);
                if (opening.IsCancellationRequested || generation != _generation
                    || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
                if (target.EntriesForFlags is { } build) entries = build(flags);
                target = target with { Flags = flags, Entries = entries };
            }
            if (entries.Count == 0) return;
            _target = target;
            _shellPanel = ShellPage.Current?.GetCardMenuOverlay(_page);
            if (_shellPanel is { } panel)
            {
                panel.PreviewKeyDown += OnMenuKeyDown;
                panel.PreviewKeyUp += OnMenuKeyUp;
            }
            var anchor = target.Anchor ?? _rust()?.FocusedArt();
            _menu.Show(entries, overlay => Anchor(overlay, anchor), _shellPanel, useRust: true);
            target.Opened?.Invoke();
        }
        catch (OperationCanceledException) when (opening.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Rust card menu load", ex);
            if (generation == _generation)
            {
                Close();
                _menu.ShowStatus("Couldn't load card actions. Try again.");
            }
        }
        finally
        {
            if (ReferenceEquals(_opening, opening))
            {
                _opening = null;
                opening.Dispose();
                if (!_menu.IsOpen && ReferenceEquals(_active, this)) _active = null;
            }
        }
    }

    private Rect Anchor(UIElement overlay, Rect? art) => art is { } rect
        ? _host.TransformToVisual(overlay).TransformBounds(new Rect(rect.X, rect.Y, rect.Width, 0))
        : _host.TransformToVisual(overlay).TransformBounds(new Rect(0, 0, _host.ActualWidth, 0));

    private void OnMenuKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Handled || !IsOpen) return;
        if (_heldKey == e.OriginalKey)
        {
            e.Handled = true;
            return;
        }
        if (e.OriginalKey is VirtualKey.Escape or VirtualKey.Back or VirtualKey.GamepadB or VirtualKey.GamepadMenu or VirtualKey.Application)
        {
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) Close();
        }
        else if (_menu.IsOpen)
        {
            _menu.HandleNavigation(e);
        }
    }

    private void OnMenuKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (SwallowClosingKeyUp(e)) return;
        // A short Select's key-up belongs to KeyUp, which replays the press to Rust; only a hold's is the menu's.
        if (_heldKey != e.OriginalKey || !(IsOpen || _longPress)) return;
        e.Handled = true;
        _heldKey = null;
    }

    private async void OnChosen(CardAction action)
    {
        if (_target is not { } target || Session.Client is not { } client) return;
        Close();
        if (target.Chosen is { } chosen)
        {
            chosen(action);
            return;
        }
        if (!_pending.Add(target.ContentId)) return;
        var profile = client.ProfileId;
        try
        {
            var updated = CardMenu.Toggle(target.Flags, action);
            target.Apply(updated, action);
            await CardMenu.ToggleAsync(client.Detail, target.ContentId, target.Flags, action);
            target.Written?.Invoke(action);
        }
        catch (Exception ex)
        {
            Log.Error("Rust card menu action", ex);
            if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            target.Restore();
            _menu.ShowStatus($"Couldn't update. {FailureText.For(ex, "Try again.")}");
        }
        finally
        {
            _pending.Remove(target.ContentId);
        }
    }

    internal bool Close(bool restore = true)
    {
        var wasOpen = IsOpen;
        if (wasOpen) _closedAt = Environment.TickCount64;
        _generation++;
        _opening?.Cancel();
        _opening = null;
        if (_shellPanel is { } panel)
        {
            panel.PreviewKeyDown -= OnMenuKeyDown;
            panel.PreviewKeyUp -= OnMenuKeyUp;
            _shellPanel = null;
        }
        // Hide first: while the menu shows, it keeps focus on itself and the host can't take it.
        _menu.Hide();
        _target = null;
        if (ReferenceEquals(_active, this)) _active = null;
        if (wasOpen && restore)
        {
            _host.Focus(FocusState.Programmatic);
            _rust()?.SetFocused(true);
        }
        return wasOpen;
    }
}
