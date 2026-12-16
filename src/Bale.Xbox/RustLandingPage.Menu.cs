#if DEBUG_SERVER
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The card menu over the Rust landing (CardMenuHost's behaviour for cards that are no XAML controls): Menu, or A held
/// 500 ms, opens CardActionMenu on the focused card in the shell's overlay; Details opens the shell's synopsis reader.
/// And a library's partial-refill warning (BrowsePage.Library.cs), Down from the last row onto its Retry.
/// </summary>
public sealed partial class RustLandingPage
{
    private readonly CardActionMenu _menu = new();
    private readonly DispatcherTimer _hold = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private readonly HashSet<string> _menuPending = new(StringComparer.Ordinal);
    private MenuTarget? _menuTarget;
    private OverlayMenuPanel? _shellPanel;
    private SkylineModalDialog? _reader;
    private VirtualKey? _heldKey;
    private bool _longPress;
    private bool _playing;
    private int _menuGeneration;
    private string? _libraryWarning;

    private sealed record MenuTarget(MediaCard Card, MediaRow Row, IReadOnlyList<CardMenuEntry> Entries);

    private bool MenuIsOpen => _menu.IsOpen || _reader is not null;

    private void InitMenu()
    {
        Root.Children.Add(_menu);
        PreviewKeyDown += OnMenuKeyDown;
        _hold.Tick += (_, _) =>
        {
            _hold.Stop();
            if (_heldKey is null) return;
            _longPress = true;
            OpenMenu();
        };
        _menu.Dismissed += () => CloseMenu();
        _menu.Chosen += OnMenuChosen;
        LibraryRefillRetryButton.Click += (_, _) =>
        {
            // TvLibraryDetailScreen.kt's warning disappears on retry; focus goes back to the rows first.
            RestoreFocus();
            ShowLibraryWarning(null);
            _ = LoadAsync(quiet: true);
        };
        LibraryRefillWarning.PreviewKeyDown += OnWarningKeyDown;
    }

    /// <summary>Host's keys before Rust's: Menu opens the card menu; A waits for its release (a hold opens the menu).</summary>
    private bool MenuKey(KeyRoutedEventArgs e)
    {
        if (_heldKey == e.OriginalKey)
        {
            // TvMediaCardActions.kt swallows the rest of the opening hold, repeats included.
            e.Handled = true;
            return true;
        }
        if (MenuCard() is null) return false;
        if (e.OriginalKey is VirtualKey.GamepadMenu or VirtualKey.Application)
        {
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) OpenMenu();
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

    /// <summary>The held key's release: a short press is Rust's activation after all, a long one was the menu's.</summary>
    private bool MenuKeyUp(KeyRoutedEventArgs e)
    {
        if (_heldKey != e.OriginalKey) return false;
        e.Handled = true;
        _hold.Stop();
        _heldKey = null;
        if (_longPress || _rust is not { } rust) return true;
        rust.Key(e.OriginalKey, down: true, repeat: false);
        rust.Key(e.OriginalKey, down: false, repeat: false);
        return true;
    }

    /// <summary>The focused title card, which has a menu (TvCollectionRow.kt: collection cards have none).</summary>
    private MediaCard? MenuCard() =>
        CardAt(_focusRow, _focusColumn) is { IsCollection: false } card && HasFocus ? card : null;

    private void OpenMenu()
    {
        if (MenuIsOpen || Session.Client is not { } client || _rust is not { } rust || MenuCard() is not { } card
            || _menuPending.Contains(card.ContentId) || ShellPage.Current is not { } shell) return;
        var row = _rows[_focusRow];
        CardMenuHost.CloseActive();
        var reader = shell.GetLandingReader(this);
        var entries = CardMenu.ForCard(card, _feed == Feed.Home, row.SectionType, landing: reader is not null);
        _menuGeneration++;
        _menuTarget = new MenuTarget(card, row, entries);
        _shellPanel = shell.GetCardMenuOverlay(this);
        if (_shellPanel is { } panel)
        {
            panel.UseRust = DebugRustLanding.Enabled;
            panel.PreviewKeyDown += OnMenuKeyDown;
            panel.PreviewKeyUp += OnMenuKeyUp;
        }
        var art = rust.FocusedArt();
        _menu.Show(entries, overlay => Anchor(overlay, art), _shellPanel);
    }

    // The top edge of the card's art, as CardActionMenu anchors on a XAML card's resting art slot.
    private Rect Anchor(UIElement overlay, Rect? art) => art is { } rect
        ? Host.TransformToVisual(overlay).TransformBounds(new Rect(rect.X, rect.Y, rect.Width, 0))
        : Host.TransformToVisual(overlay).TransformBounds(new Rect(0, 0, Host.ActualWidth, 0));

    private void OnMenuKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Handled || !MenuIsOpen) return;
        if (_heldKey == e.OriginalKey)
        {
            e.Handled = true;
            return;
        }
        if (e.OriginalKey is VirtualKey.Escape or VirtualKey.Back or VirtualKey.GamepadB or VirtualKey.GamepadMenu or VirtualKey.Application)
        {
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) CloseMenu();
        }
        else if (_menu.IsOpen)
        {
            _menu.HandleNavigation(e);
        }
    }

    // The opening hold's release lands on the menu: it is swallowed there (TvMediaCardActions.kt).
    private void OnMenuKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_heldKey != e.OriginalKey) return;
        e.Handled = true;
        _heldKey = null;
    }

    private async void OnMenuChosen(CardAction action)
    {
        if (_menuTarget is not { } target || Session.Client is not { } client) return;
        var card = target.Card;
        if (action == CardAction.Details)
        {
            if (ShellPage.Current?.GetLandingReader(this) is { } reader) await ReadDetailsAsync(client, card, reader);
            return;
        }
        CloseMenu();
        if (action == CardAction.Play)
        {
            await PlayAsync(client, card);
            return;
        }
        if (!_menuPending.Add(card.ContentId)) return;
        var profile = client.ProfileId;
        try
        {
            if (action == CardAction.RemoveFromHome)
            {
                // HomeViewModel: the card stays on a failed dismissal and goes only once the server took it.
                await client.Browse.DismissFromHomeAsync(card);
                if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
                _home.SetRows(HomeCardDismissal.Remove(_home.AvailableRows, card));
                if (_rust is { } rust) Apply(rust, _home.Rows, null);
            }
            else
            {
                var flags = CardMenu.Toggle(card.Flags, action);
                Replace(card, (action == CardAction.Watched ? card.WithPlayed(flags.Played) : card) with { Flags = flags });
                await CardMenu.ToggleAsync(client.Detail, card.ContentId, card.Flags, action);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Rust landing: card action", ex);
            if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            if (action != CardAction.RemoveFromHome) Replace(card, card);
            _menu.ShowStatus(action == CardAction.RemoveFromHome ? "Couldn't remove that from Home. Try again." : "Couldn't update that. Try again.");
        }
        finally
        {
            _menuPending.Remove(card.ContentId);
        }
    }

    /// <summary>BrowsePage.OnCardChanged: every appearance of the title takes the changed card, and Rust redraws.</summary>
    private void Replace(MediaCard before, MediaCard after)
    {
        IReadOnlyList<MediaRow> Swap(IReadOnlyList<MediaRow> rows) => rows.Select(row => row.Cards.Any(card => card.ContentId == before.ContentId)
            ? row with { Cards = row.Cards.Select(card => card.ContentId == before.ContentId ? after : card).ToList() }
            : row).ToList();
        _rows = Swap(_rows);
        if (_feed == Feed.Home) _home.SetRows(Swap(_home.AvailableRows));
        if (_rust is { } rust && _rows.Count > 0) ShowRows(rust);
    }

    /// <summary>BrowsePage.OnCardPlayRequested: Continue Watching's Play/Resume starts the card's own target.</summary>
    private async Task PlayAsync(SiloClient client, MediaCard card)
    {
        if (_playing) return;
        _playing = true;
        var profile = client.ProfileId;
        try
        {
            var request = await CardPlayback.RequestAsync(client, card);
            // Detail, Back or a profile change while the target loaded owns the next screen: never push over it.
            if (_rust is null || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            if (request is null)
            {
                ExitNotice.ShowShort(CardPlayback.LoadFailed);
                return;
            }
            ShellPage.Current?.OpenPlayer(request);
        }
        catch (Exception ex)
        {
            Log.Info($"Rust landing: play handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            ExitNotice.ShowShort(CardPlayback.LoadFailed);
        }
        finally
        {
            _playing = false;
        }
    }

    /// <summary>CardMenuHost.ReadDetailsAsync: the reader with the card's facts, then its detail's.</summary>
    private async Task ReadDetailsAsync(SiloClient client, MediaCard card, SkylineModalDialog reader)
    {
        _reader = reader;
        reader.Dismissed += OnReaderDismissed;
        HideMenu();
        var generation = _menuGeneration;
        var profile = client.ProfileId;
        var content = SynopsisReaderContent.FromCard(card);
        bool StillReading() => generation == _menuGeneration && _rust is not null && ReferenceEquals(client, Session.Client)
            && client.ProfileId == profile && ReferenceEquals(_reader, reader);
        try
        {
            var load = client.Detail.GetAsync(card.ContentId);
            if (!load.IsCompleted) reader.ShowReader(content with { Synopsis = "Loading details…" }, RestoreFocus);
            var detail = await load;
            if (!StillReading()) return;
            content = SynopsisReaderContent.FromCard(card, detail, fillPartialFacts: true);
            if (reader.IsOpen) reader.SetReaderContent(content);
            else reader.ShowReader(content, RestoreFocus);
        }
        catch (Exception error)
        {
            Log.Info($"Rust landing: card details load failed ({error.GetType().Name})");
            if (!StillReading()) return;
            content = content with { Synopsis = content.Synopsis ?? "Couldn't load details. Try again." };
            if (reader.IsOpen) reader.SetReaderContent(content);
            else reader.ShowReader(content, RestoreFocus);
        }
    }

    private void OnReaderDismissed() => CloseMenu();

    /// <summary>Closes the menu or the reader, focus back on the card; false when neither was open.</summary>
    private bool CloseMenu(bool restore = true)
    {
        if (!MenuIsOpen && _menuTarget is null) return false;
        _menuGeneration++;
        HideMenu();
        if (_reader is { } reader)
        {
            _reader = null;
            reader.Dismissed -= OnReaderDismissed;
            reader.Hide();
        }
        _menuTarget = null;
        if (restore && _rust is not null) RestoreFocus();
        return true;
    }

    private void HideMenu()
    {
        if (_shellPanel is { } panel)
        {
            panel.UseRust = false;
            panel.PreviewKeyDown -= OnMenuKeyDown;
            panel.PreviewKeyUp -= OnMenuKeyUp;
            _shellPanel = null;
        }
        _menu.Hide();
    }

    private void ShowLibraryWarning(string? message)
    {
        _libraryWarning = message;
        LibraryRefillText.Text = message ?? string.Empty;
        LibraryRefillWarning.Visibility = message is null ? Visibility.Collapsed : Visibility.Visible;
    }

    /// <summary>TvLibraryDetailScreen.kt.RecommendedTab: Down from the last row reaches the warning's Retry.</summary>
    private bool WarningKey(KeyRoutedEventArgs e)
    {
        if (LibraryRefillWarning.Visibility != Visibility.Visible || _rows.Count == 0 || _focusRow != _rows.Count - 1
            || e.OriginalKey is not (VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown)) return false;
        e.Handled = true;
        LibraryRefillRetryButton.Focus(FocusState.Keyboard);
        return true;
    }

    /// <summary>Back on the warning's Retry returns to the rows (true), as Up does.</summary>
    private bool LeaveWarning()
    {
        if (LibraryRefillRetryButton.FocusState == FocusState.Unfocused) return false;
        RestoreFocus();
        return true;
    }

    private void OnWarningKeyDown(object sender, KeyRoutedEventArgs e)
    {
        switch (e.OriginalKey)
        {
            case VirtualKey.Up:
            case VirtualKey.GamepadDPadUp:
            case VirtualKey.GamepadLeftThumbstickUp:
                e.Handled = true;
                RestoreFocus();
                break;
            case VirtualKey.Down:
            case VirtualKey.Left:
            case VirtualKey.Right:
            case VirtualKey.GamepadDPadDown:
            case VirtualKey.GamepadDPadLeft:
            case VirtualKey.GamepadDPadRight:
            case VirtualKey.GamepadLeftThumbstickDown:
            case VirtualKey.GamepadLeftThumbstickLeft:
            case VirtualKey.GamepadLeftThumbstickRight:
                e.Handled = true;
                break;
        }
    }
}
#endif
