#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>Target card for <see cref="RustCardMenuHost"/>: entries, anchor rect, optimistic update and rollback.</summary>
internal sealed record RustCardTarget(
    string ContentId,
    ItemFlags Flags,
    IReadOnlyList<CardMenuEntry> Entries,
    Action<ItemFlags, CardAction> Apply,
    Action Restore,
    Rect? Anchor,
    Func<CancellationToken, Task<ItemFlags>>? FetchFlags = null,
    Func<ItemFlags, IReadOnlyList<CardMenuEntry>>? EntriesForFlags = null);

/// <summary>
/// Shared Menu/Application/hold-Select card menu host for Rust pages (<see cref="CalendarPage"/>, <see cref="RustGridPage"/>,
/// <see cref="RustSearchPage"/>, <see cref="RustPersonPage"/>, <see cref="RustDetailPage"/>). Draws with the Rust menu
/// panel (<see cref="DebugRustPanel"/>) anchored to the focused Rust card, with optimistic writes and rollback matching
/// <see cref="CardMenuHost"/>.
/// </summary>
internal sealed class RustCardMenuHost
{
    private static RustCardMenuHost? _active;

    private readonly Page _page;
    private readonly FrameworkElement _host;
    private readonly Func<DebugRustUi?> _rust;
    private readonly Func<RustCardTarget?> _focused;
    private readonly Action _restoreFocus;
    private readonly CardActionMenu _menu = new();
    private readonly DispatcherTimer _hold = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private readonly HashSet<string> _pending = new(StringComparer.Ordinal);
    private OverlayMenuPanel? _shellPanel;
    private RustCardTarget? _target;
    private CancellationTokenSource? _opening;
    private VirtualKey? _heldKey;
    private bool _longPress;
    private int _generation;

    internal RustCardMenuHost(Page page, Grid root, FrameworkElement host, Func<DebugRustUi?> rust,
        Func<RustCardTarget?> focused, Action restoreFocus)
    {
        _page = page;
        _host = host;
        _rust = rust;
        _focused = focused;
        _restoreFocus = restoreFocus;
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

    internal static bool CloseActive() => _active?.Close() == true;

    /// <summary>Reads an item's bounding box from <see cref="DebugRustUi.Trueline"/> in <paramref name="host"/> epx.</summary>
    internal static Rect? TruelineRect(FrameworkElement host, string itemId)
    {
        if (host.ActualWidth < 1 || DebugRustUi.Trueline() is not { Json: { } json }) return null;
        try
        {
            using var doc = JsonDocument.Parse(json);
            var root = doc.RootElement;
            var screenW = root.GetProperty("screen").GetProperty("width").GetDouble();
            if (screenW <= 0) return null;
            var scale = host.ActualWidth / screenW;
            foreach (var item in root.GetProperty("items").EnumerateArray())
            {
                if (item.GetProperty("id").GetString() != itemId) continue;
                return new Rect(
                    item.GetProperty("x").GetDouble() * scale,
                    item.GetProperty("y").GetDouble() * scale,
                    item.GetProperty("w").GetDouble() * scale,
                    item.GetProperty("h").GetDouble() * scale);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Rust card menu anchor", ex);
        }
        return null;
    }

    /// <summary>Call before forwarding a key down to Rust: Menu opens the card menu; Select waits 500 ms for a hold.</summary>
    internal bool KeyDown(KeyRoutedEventArgs e)
    {
        if (_heldKey == e.OriginalKey)
        {
            e.Handled = true;
            return true;
        }
        if (IsOpen || _focused() is null) return false;
        if (e.OriginalKey is VirtualKey.GamepadMenu or VirtualKey.Application)
        {
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) _ = OpenAsync();
            return true;
        }
        if (e.OriginalKey is VirtualKey.GamepadA or VirtualKey.Enter or VirtualKey.Space && !e.KeyStatus.WasKeyDown)
        {
            e.Handled = true;
            _heldKey = e.OriginalKey;
            _longPress = false;
            _hold.Start();
            return true;
        }
        return false;
    }

    /// <summary>Call before forwarding a key up to Rust: a short Select replays down+up to Rust; a hold stays swallowed.</summary>
    internal bool KeyUp(KeyRoutedEventArgs e)
    {
        if (_heldKey != e.OriginalKey) return false;
        e.Handled = true;
        _hold.Stop();
        _heldKey = null;
        if (_longPress || _rust() is not { } rust) return true;
        rust.Key(e.OriginalKey, down: true, repeat: false);
        rust.Key(e.OriginalKey, down: false, repeat: false);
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
        CardMenuHost.CloseActive();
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
            _menu.Show(entries, overlay => Anchor(overlay, target.Anchor), _shellPanel, useRust: true);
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
        if (_heldKey != e.OriginalKey) return;
        e.Handled = true;
        _heldKey = null;
    }

    private async void OnChosen(CardAction action)
    {
        if (_target is not { } target || Session.Client is not { } client) return;
        Close();
        if (!_pending.Add(target.ContentId)) return;
        var profile = client.ProfileId;
        try
        {
            var updated = CardMenu.Toggle(target.Flags, action);
            target.Apply(updated, action);
            await CardMenu.ToggleAsync(client.Detail, target.ContentId, target.Flags, action);
        }
        catch (Exception ex)
        {
            Log.Error("Rust card menu action", ex);
            if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            target.Restore();
            _menu.ShowStatus($"Couldn't update. {ex.Message}");
        }
        finally
        {
            _pending.Remove(target.ContentId);
        }
    }

    internal bool Close(bool restore = true)
    {
        var wasOpen = IsOpen;
        _generation++;
        _opening?.Cancel();
        _opening = null;
        if (_shellPanel is { } panel)
        {
            panel.PreviewKeyDown -= OnMenuKeyDown;
            panel.PreviewKeyUp -= OnMenuKeyUp;
            _shellPanel = null;
        }
        _menu.Hide();
        _target = null;
        if (ReferenceEquals(_active, this)) _active = null;
        if (wasOpen && restore) _restoreFocus();
        return wasOpen;
    }
}
#endif
