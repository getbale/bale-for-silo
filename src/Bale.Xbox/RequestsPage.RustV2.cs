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
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Request rows in the shared Rust landing, drawn in Host. This page owns the feed, timed Select, navigation, toast and
/// action dialog; the landing owns rail movement, focus and the hero dwell. A failed open shows the error state
/// (RustPageFailure, behavior-spec ST-6).
/// </summary>
public sealed partial class RequestsPage
{
    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustEventsAttached;
    private (int Row, int Card) _rustFocus = (-1, -1);
    private RequestCardView? _rustPressed;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private readonly Dictionary<string, int> _rustSlots = new();
    private readonly Dictionary<string, RustLandingHero> _rustHeroes = new();
    private string? _rustRowsJson;
    private int _rustHeroVersion;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>Whether <paramref name="source"/> is the Rust page: its keys are its own, not the focus router's.</summary>
    internal bool RustOwnsFocus(DependencyObject? source) => _rust is not null && ReferenceEquals(source, Host);

    private bool RustFocused => _rust is not null && Host.FocusState != FocusState.Unfocused;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, () =>
        {
            SyncRust();
            FocusContent();
        });
        Host.Title = "Requests";
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    /// <summary>Opens or closes the Rust page as the page is now, then sends it.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active)
        {
            CloseRust();
            _failure.Hide();
            return;
        }
        if (_failure.IsShown) return;
        if (_rust is null && (Root.ActualWidth < 1 || Root.ActualHeight < 1))
        {
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                Root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        if (_rust is null)
        {
            Host.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            var container = _rustContainer;
            _rust = RustPageFailure.Open(() => RustUi.OpenLanding(compositor, container, (float)Root.ActualWidth,
                (float)Root.ActualHeight, PixelScale, OnRustEvent));
            if (_rust is null)
            {
                CloseRust();
                _failure.Show();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(Host, _rustContainer);
            _rustLife = new CancellationTokenSource();
            _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
            _rustEventsAttached = true;
        }
        SendRust();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (!_active) return;
        SyncRust();
        // Focus the page when it had focus (or was to take it) before it had a size.
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        if (_entryPending || (focused is not null && XamlFocusRouter.Within(focused, this) && !XamlFocusRouter.Within(focused, ActionDialog)))
            FocusContent();
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            Root.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
        if (_rustEventsAttached)
        {
            Application.Current.Suspending -= OnRustSuspending;
            Application.Current.Resuming -= OnRustResuming;
            _rustEventsAttached = false;
        }
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        Host.Clear();
        Host.Visibility = Visibility.Collapsed;
        _rustLife?.Cancel();
        _rustLife?.Dispose();
        _rustLife = null;
        _rustPictures.Clear();
        _rustHeroes.Clear();
        _rustRowsJson = null;
        _rustHeroVersion++;
        _rustFocus = (-1, -1);
        _rustPressed = null;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void SendRust()
    {
        if (_rust is not { } rust) return;
        if (_state == PageState.Error)
            rust.SetLandingState(RustUi.LandingState.Error, _errorText, button: "Retry");
        else if (_state == PageState.Empty)
            rust.SetLandingState(RustUi.LandingState.Empty, "Nothing here yet",
                "Use Search to find a movie or series to request");
        else if (_state == PageState.Loading)
            rust.SetLandingState(RustUi.LandingState.Loading);
        else if (_rows.Count > 0)
        {
            var rows = _rows.Select(row => new RustLandingRow(row.Title, false,
                row.Cards.Select(card => RustRequestDetailItems.LandingCard(card.Item, _rustHeroes.GetValueOrDefault(card.Item.Key))).ToArray(),
                RememberedColumn(row), _rustSlots.GetValueOrDefault(row.Key)));
            var json = RustLandingItems.Json(rows, null, CardOverlayPreset.Classic,
                pictureKey: url => RustUi.PictureKey(_rustPictures, url));
            if (json != _rustRowsJson)
            {
                _rustRowsJson = json;
                var row = _lastRow is { } last && _rows.Contains(last) ? last : _rows[0];
                rust.SetRows(json, _rows.IndexOf(row), RememberedColumn(row));
            }
            rust.SetLandingState(RustUi.LandingState.Content);
        }
    }

    private static int RememberedColumn(RequestRowView row) =>
        row.LastFocused is { } remembered ? Math.Max(0, row.Cards.IndexOf(remembered)) : 0;

    private async Task EnrichRustHeroAsync(RustUi rust, RequestTitle item, CancellationToken token)
    {
#if DEBUG_SERVER
        if (DebugRequestsSample.Active) return;
#endif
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
            if (hero.Logo is { } url) hero = hero with { Logo = RustUi.PictureKey(_rustPictures, url) };
            rust.SetHero(RustLandingItems.HeroJson(item.Key, hero, includeLogo: true));
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex) { Log.Error("Rust requests hero", ex); }
    }

    /// <summary>A poster through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverRustPictureAsync(RustUi rust, string key, CancellationToken cancellation)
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
        if (_rust is not { } rust) return false;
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
        return Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused;
    }

    private RequestCardView? RustCard() =>
        _rustFocus is var (row, card) && row >= 0 && row < _rows.Count && card >= 0 && card < _rows[row].Cards.Count
            ? _rows[row].Cards[card] : null;

    /// <summary>The page's preview key handler while the Rust page has focus: Select and Menu on a card are timed
    /// here; directions go to the host. False when the Rust page doesn't have focus.</summary>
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
    private void RustHoldElapsed()
    {
        if (_rust is null || _rustPressed is not { } card) return;
        if (ReferenceEquals(RustCard(), card)) ShowActions(card);
    }

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                _entryPending = false;
                ShellPage.Current?.FocusRequestsAvatar();
                e.Handled = true;
                break;
            // LeaveBack: the shell's Back takes the key.
        }
    }

    private void OnRustEvent(RustUi.LandingEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case RustUi.LandingEventKind.Focus:
                _rustFocus = (first, second);
                var flat = first >= 0 && first < _rows.Count && second >= 0
                    ? _rows.Take(first).Sum(row => row.Cards.Count) + second : -1;
                Host.FocusChanged(flat, text);
                // Only a move the viewer made: the page's own sends must not move the remembered card.
                if (!RustFocused || _updating || _leaving || RustCard() is not { } card) break;
                var focusedRow = _rows[first];
                _lastRow = focusedRow;
                focusedRow.LastFocused = card;
                _rustSlots[focusedRow.Key] = rust.ReturnSlot;
                break;
            case RustUi.LandingEventKind.Hero:
                if (first >= 0 && first < _rows.Count && second >= 0 && second < _rows[first].Cards.Count
                    && _rows[first].Cards[second].Item is { } item && item.Key == text)
                    _ = EnrichRustHeroAsync(rust, item, _rustLife?.Token ?? CancellationToken.None);
                break;
            case RustUi.LandingEventKind.Button:
                OnRetry();
                break;
            case RustUi.LandingEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
        }
    }
}
