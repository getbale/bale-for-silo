using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The card menu over the Rust landing (the shared card-menu behaviour for Rust cards): Menu, or A held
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

    /// <summary>The card the menu is for and its place in the rows it was opened over, which the menu holds.</summary>
    private sealed record MenuTarget(MediaCard Card, LandingRows Rows, int Row, int Column);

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
        if (!OnMenuCard) return false;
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

    /// <summary>A title card has focus, which has a menu (TvCollectionRow.kt: collection cards have none).</summary>
    private bool OnMenuCard => HasFocus && _focusRow >= 0 && _focusRow < RowCount && Rows!.Rows[_focusRow] is { Collections: false } row
        && _focusColumn >= 0 && _focusColumn < row.Cards;

    private void OpenMenu()
    {
        if (MenuIsOpen || Session.Client is not { } client || _rust is not { } rust || !OnMenuCard
            || Rows is not { } rows || rows.MediaCard(_focusRow, _focusColumn) is not { } card
            || _menuPending.Contains(card.ContentId) || ShellPage.Current is not { } shell) return;
        var reader = shell.GetReader(this);
        var entries = CardMenu.ForCard(card, _feed != Feed.ForYou, rows.Rows[_focusRow].SectionType, landing: reader is not null);
        _menuGeneration++;
        SetMenuTarget(new MenuTarget(card, rows.Hold(), _focusRow, _focusColumn));
        _shellPanel = shell.GetCardMenuOverlay(this);
        if (_shellPanel is { } panel)
        {
            panel.PreviewKeyDown += OnMenuKeyDown;
            panel.PreviewKeyUp += OnMenuKeyUp;
        }
        var art = rust.FocusedArt();
        _menu.Show(entries, overlay => Anchor(overlay, art), _shellPanel, useRust: true);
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
        var library = target.Rows.Rows[target.Row].OpensIn;
        if (action == CardAction.Details)
        {
            if (ShellPage.Current?.GetReader(this) is { } reader) await ReadDetailsAsync(client, card, library, reader);
            return;
        }
        // The rows the card was pressed in: an edit starts from its place in them, and a failed one goes back to them.
        using var pressed = target.Rows.Hold();
        CloseMenu();
        if (action == CardAction.Play)
        {
            await PlayAsync(client, card, library);
            return;
        }
        if (!_menuPending.Add(card.ContentId)) return;
        var profile = client.ProfileId;
        var moved = false;
        _reads.BeginChange();
        try
        {
            if (action == CardAction.RemoveFromHome)
            {
                // HomeViewModel: the card stays on a failed dismissal and goes only once the server took it.
                await client.Browse.DismissFromHomeAsync(card);
                if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
                if (Rows is { } rows) SetRows(rows.WithoutDismissed(pressed, target.Row, target.Column));
                if (_rust is { } rust) Apply(rust, null);
                moved = true;
            }
            else
            {
                var flags = CardMenu.Toggle(card.Flags, action);
                // Watched and unwatched both clear the resume progress.
                var edit = new PageFlags(card.ContentId, flags.InWatchlist, flags.IsFavorite, flags.Played, ClearProgress: action == CardAction.Watched);
                Replace(rows => rows.WithFlags(edit));
                await CardMenu.ToggleAsync(client.Detail, card.ContentId, card.Flags, action);
                moved = action == CardAction.Watched;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Rust landing: card action", ex);
            if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            if (action != CardAction.RemoveFromHome) Replace(rows => rows.WithCardsFrom(pressed, card.ContentId));
            _menu.ShowStatus(action == CardAction.RemoveFromHome ? "Couldn't remove that. Try again." : "Couldn't update that. Try again.");
        }
        finally
        {
            _menuPending.Remove(card.ContentId);
            // Home hears of the change from the events socket, and reads its rows again.
            if (_reads.EndChange(moved && _feed == Feed.Library)) _ = LoadAsync(quiet: true);
        }
    }

    /// <summary>BrowsePage.OnCardChanged: every appearance of the title takes the change, and Rust redraws.</summary>
    private void Replace(Func<LandingRows, LandingRows> edit)
    {
        if (Rows is not { } rows) return;
        SetRows(edit(rows));
        if (_rust is { } rust && RowCount > 0) ShowRows(rust);
    }

    /// <summary>BrowsePage.OnCardPlayRequested: Continue Watching's Play/Resume starts the card's own target.</summary>
    private async Task PlayAsync(SiloClient client, MediaCard card, string? library)
    {
        if (_playing) return;
        _playing = true;
        var profile = client.ProfileId;
        try
        {
            var request = await CardPlayback.RequestAsync(client, CardMenu.PlayTarget(card), library);
            // Detail, Back or a profile change while the target loaded owns the next screen: never push over it.
            if (_rust is null || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            if (request is null)
            {
                Toasts.Show(CardPlayback.LoadFailed);
                return;
            }
            ShellPage.Current?.OpenPlayer(request);
        }
        catch (Exception ex)
        {
            Log.Info($"Rust landing: play handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            Toasts.Show(CardPlayback.LoadFailed);
        }
        finally
        {
            _playing = false;
        }
    }

    /// <summary>The card menu's Details: the reader with the card's facts, then its detail's.</summary>
    private async Task ReadDetailsAsync(SiloClient client, MediaCard card, string? library, SkylineModalDialog reader)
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
            var load = client.Detail.GetAsync(card.ContentId, library);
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
        SetMenuTarget(null);
        if (restore && _rust is not null) RestoreFocus();
        return true;
    }

    private void SetMenuTarget(MenuTarget? target)
    {
        _menuTarget?.Rows.Dispose();
        _menuTarget = target;
    }

    private void HideMenu()
    {
        if (_shellPanel is { } panel)
        {
            panel.PreviewKeyDown -= OnMenuKeyDown;
            panel.PreviewKeyUp -= OnMenuKeyUp;
            _shellPanel = null;
        }
        _menu.Hide(Host);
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
        if (LibraryRefillWarning.Visibility != Visibility.Visible || RowCount == 0 || _focusRow != RowCount - 1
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
