#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core.Requests;
using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The rust-requests switch feeds request rows into the shared Rust landing. The XAML host owns the feed, timed
/// Select, navigation, toast and action dialog. The landing owns rail movement, focus and the hero dwell.
/// </summary>
public sealed partial class RequestsPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustRedirectsHooked;
    private (int Row, int Card) _rustFocus = (-1, -1);
    private RequestCardView? _rustPressed;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private readonly Dictionary<string, int> _rustSlots = new();
    private readonly Dictionary<string, RustLandingHero> _rustHeroes = new();
    private string? _rustRowsJson;
    private int _rustHeroVersion;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private Grid PageRoot => (Grid)Content;

    /// <summary>Whether <paramref name="source"/> is the Rust page: its keys are its own, not the focus router's.</summary>
    internal bool RustOwnsFocus(DependencyObject? source) => _rust is not null && ReferenceEquals(source, _rustHost);

    internal bool UsesRustLanding => _rust is { IsOpen: true };

    private bool RustFocused => _rust is not null && _rustHost is { FocusState: not FocusState.Unfocused };

    /// <summary>Opens or closes the Rust page as the switch and the page are now, then sends it.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustRequests.Enabled || !_active)
        {
            CloseRust();
            return;
        }
        var root = PageRoot;
        if (_rust is null && (root.ActualWidth < 1 || root.ActualHeight < 1))
        {
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        if (_rust is null)
        {
            if (_rustHost is null)
            {
                _rustHost = new RustGridHost
                {
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Stretch,
                    IsTabStop = true,
                    UseSystemFocusVisuals = false,
                    XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
                    Title = "Requests",
                };
                _rustHost.SizeChanged += (_, e) =>
                {
                    _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                };
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                root.Children.Insert(root.Children.IndexOf(ErrorPanel) + 1, _rustHost);
            }
            if (!_rustRedirectsHooked)
            {
                // XAML focus that lands on the invisible page (a closed dialog, the router) moves to Rust; focus that
                // would land there from outside the page (the top bar while the switch flips mid-page) stays put.
                _rustRedirectsHooked = true;
                StateOwner.GettingFocus += KeepOutsideFocus;
                RetryButton.GettingFocus += KeepOutsideFocus;
                Rows.GettingFocus += KeepOutsideFocus;
                StateOwner.GotFocus += (_, _) => FocusRust();
                RetryButton.GotFocus += (_, _) => FocusRust();
                Rows.GotFocus += (_, _) => FocusRust();
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenLanding(compositor, _rustContainer, (float)root.ActualWidth, (float)root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            SetXamlShown(false);
            _art?.Hide();
            _rustLife = new CancellationTokenSource();
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private void SetXamlShown(bool shown)
    {
        Wash.Opacity = ArtBox.Opacity = shown ? 1 : 0;
        MarqueeRegion.Opacity = RowsScroller.Opacity = StateOwner.Opacity = ErrorPanel.Opacity = shown ? 1 : 0;
        MarqueeRegion.IsHitTestVisible = RowsScroller.IsHitTestVisible = StateOwner.IsHitTestVisible = ErrorPanel.IsHitTestVisible = shown;
    }

    private void KeepOutsideFocus(UIElement sender, GettingFocusEventArgs args)
    {
        if (_rust is null || args.OldFocusedElement is not DependencyObject old) return;
        if (!XamlFocusRouter.Within(old, this)) args.TryCancel();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        PageRoot.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        SyncRust();
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        if (_rust is not null && focused is not null && XamlFocusRouter.Within(focused, this) && !XamlFocusRouter.Within(focused, ActionDialog))
            FocusRust();
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            PageRoot.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
        if (_rustHost is null) return;
        var hadFocus = _rustHost.FocusState != FocusState.Unfocused;
        var preview = RustCard() ?? _preview;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        _rustLife?.Cancel();
        _rustLife?.Dispose();
        _rustLife = null;
        _rustPictures.Clear();
        _rustHeroes.Clear();
        _rustRowsJson = null;
        _rustHeroVersion++;
        _rustFocus = (-1, -1);
        _rustPressed = null;
        SetXamlShown(true);
        if (_active && preview is not null) ShowPreview(preview);
        if (hadFocus && _active) FocusContent();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void SendRust()
    {
        if (_rust is not { } rust) return;
        if (ErrorPanel.Visibility == Visibility.Visible)
            rust.SetLandingState(DebugRustUi.LandingState.Error, ErrorText.Text, button: RetryButton.Content as string);
        else if (StateOwner.Visibility == Visibility.Visible)
        {
            if (EmptyPanel.Visibility == Visibility.Visible)
                rust.SetLandingState(DebugRustUi.LandingState.Empty, "Nothing here yet",
                    "Use Search to find a movie or series to request");
            else rust.SetLandingState(DebugRustUi.LandingState.Loading);
        }
        else if (_rows.Count > 0)
        {
            var rows = _rows.Select(row => new RustLandingRow(row.Title, false,
                row.Cards.Select(card => RustRequestDetailItems.LandingCard(card.Item, _rustHeroes.GetValueOrDefault(card.Item.Key))).ToArray(),
                RememberedColumn(row), _rustSlots.GetValueOrDefault(row.Key)));
            var json = RustLandingItems.Json(rows, null, CardOverlayPreset.Classic,
                pictureKey: url => DebugRustUi.PictureKey(_rustPictures, url));
            if (json != _rustRowsJson)
            {
                _rustRowsJson = json;
                var row = _lastRow is { } last && _rows.Contains(last) ? last : _rows[0];
                rust.SetRows(json, _rows.IndexOf(row), RememberedColumn(row));
            }
            rust.SetLandingState(DebugRustUi.LandingState.Content);
        }
    }

    private static int RememberedColumn(RequestRowView row) =>
        row.LastFocused is { } remembered ? Math.Max(0, row.Cards.IndexOf(remembered)) : 0;

    private async Task EnrichRustHeroAsync(DebugRustUi rust, RequestTitle item, CancellationToken token)
    {
        if (DebugRequestsSample.Active) return;
        if (Session.Client is not { } client) return;
        var version = ++_rustHeroVersion;
        try
        {
            var state = await client.Requests.LoadDetailAsync(item.MediaType, item.TmdbId, cancellationToken: token);
            var hero = RustRequestDetailItems.LandingHero(item, state);
            if (item.LibraryItemToOpen is { } id)
            {
                try
                {
                    var detail = await client.Detail.GetAsync(id);
                    hero = hero with { Logo = detail.LogoUrl?.AbsoluteUri };
                }
                catch (Exception ex) { Log.Error("Rust requests library artwork", ex); }
            }
            if (token.IsCancellationRequested || version != _rustHeroVersion || !ReferenceEquals(rust, _rust)
                || !ReferenceEquals(client, Session.Client)) return;
            if (_rustHeroes.TryGetValue(item.Key, out var previous)
                && RustLandingItems.HeroJson(item.Key, previous) == RustLandingItems.HeroJson(item.Key, hero)
                && previous.Logo == hero.Logo) return;
            _rustHeroes[item.Key] = hero;
            if (hero.Logo is { } url) hero = hero with { Logo = DebugRustUi.PictureKey(_rustPictures, url) };
            rust.SetHero(RustLandingItems.HeroJson(item.Key, hero, includeLogo: true));
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex) { Log.Error("Rust requests hero", ex); }
    }

    /// <summary>A poster through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverRustPictureAsync(DebugRustUi rust, string key, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (_rustPictures.GetValueOrDefault(key) is { } uri) path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust requests picture", ex);
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.LandingPicture(key, path);
    }

    /// <summary>Focus on the Rust page: the remembered card of the remembered row (the first card when
    /// <paramref name="first"/>), or whatever the state has. False until the host takes focus.</summary>
    private bool FocusRust(bool first = false)
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        if (_rows.Count > 0)
        {
            if (first) rust.FocusCard(0, 0);
            else
            {
                var row = _lastRow is { } last && _rows.Contains(last) ? last : _rows[0];
                var card = row.LastFocused is { } remembered ? Math.Max(0, row.Cards.IndexOf(remembered)) : 0;
                rust.FocusCard(_rows.IndexOf(row), card);
            }
        }
        return host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused;
    }

    private RequestCardView? RustCard() =>
        _rustFocus is var (row, card) && row >= 0 && row < _rows.Count && card >= 0 && card < _rows[row].Cards.Count
            ? _rows[row].Cards[card] : null;

    /// <summary>The page's preview key handler while the Rust page has focus: Select and Menu on a card are timed
    /// here; directions go to the host. True when the XAML handler must not run.</summary>
    private bool RustPreviewKeyDown(KeyRoutedEventArgs args)
    {
        if (!RustFocused || ActionDialog.IsOpen) return false;
        switch (args.Key)
        {
            case VirtualKey.Up or VirtualKey.Down or VirtualKey.Left or VirtualKey.Right
                or VirtualKey.GamepadDPadUp or VirtualKey.GamepadDPadDown or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadDPadRight
                or VirtualKey.GamepadLeftThumbstickUp or VirtualKey.GamepadLeftThumbstickDown
                or VirtualKey.GamepadLeftThumbstickLeft or VirtualKey.GamepadLeftThumbstickRight:
                _focusVersion++;
                CancelPress();
                _rustPressed = null;
                return true;
            case VirtualKey.Application or VirtualKey.GamepadMenu when RustCard() is { } card:
                args.Handled = true;
                if (!args.KeyStatus.WasKeyDown) ShowActions(card);
                return true;
            case VirtualKey.Enter or VirtualKey.Space or VirtualKey.GamepadA when RustCard() is { } card:
                args.Handled = true;
                if (args.KeyStatus.WasKeyDown || _heldKey is not null) return true;
                _rustPressed = card;
                _heldKey = args.Key;
                _longPress = false;
                _holdTimer.Start();
                return true;
            default:
                return true;
        }
    }

    /// <summary>The release of a timed Select: a short press opens the card it started on.</summary>
    private bool RustPreviewKeyUp(KeyRoutedEventArgs args)
    {
        if (_rust is null || _rustPressed is null) return false;
        if (_heldKey != args.Key) return true;
        args.Handled = true;
        var card = !_longPress && ReferenceEquals(RustCard(), _rustPressed) ? _rustPressed : null;
        CancelPress();
        _rustPressed = null;
        if (card is not null) OpenCard(card);
        return true;
    }

    /// <summary>The hold elapsed on a Rust card: the action dialog for it.</summary>
    private bool RustHoldElapsed()
    {
        if (_rust is null || _rustPressed is not { } card) return false;
        if (ReferenceEquals(RustCard(), card)) ShowActions(card);
        return true;
    }

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                _entryPending = false;
                ShellPage.Current?.FocusRequestsAvatar();
                e.Handled = true;
                break;
            // LeaveBack: the shell's Back takes the key, as from the XAML rows.
        }
    }

    private void OnRustEvent(DebugRustUi.LandingEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case DebugRustUi.LandingEventKind.Focus:
                _rustFocus = (first, second);
                var flat = first >= 0 && first < _rows.Count && second >= 0
                    ? _rows.Take(first).Sum(row => row.Cards.Count) + second : -1;
                _rustHost?.FocusChanged(flat, text);
                // Only a move the viewer made: the page's own sends must not move the remembered card.
                if (!RustFocused || _updating || _leaving || RustCard() is not { } card) break;
                var focusedRow = _rows[first];
                _lastRow = focusedRow;
                focusedRow.LastFocused = card;
                _rustSlots[focusedRow.Key] = rust.ReturnSlot;
                break;
            case DebugRustUi.LandingEventKind.Hero:
                if (first >= 0 && first < _rows.Count && second >= 0 && second < _rows[first].Cards.Count
                    && _rows[first].Cards[second].Item is { } item && item.Key == text)
                    _ = EnrichRustHeroAsync(rust, item, _rustLife?.Token ?? CancellationToken.None);
                break;
            case DebugRustUi.LandingEventKind.Button:
                OnRetryClick(this, new RoutedEventArgs());
                break;
            case DebugRustUi.LandingEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
        }
    }
}
#endif
