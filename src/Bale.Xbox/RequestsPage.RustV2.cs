using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Requests;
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
/// Request rows in the shared Rust landing, drawn in Host. This page owns the rows, timed Select, navigation, toast and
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
    private (string Row, string Card)? _rustPressed;
    private CancellationTokenSource? _rustLife;

    /// <summary>The rows as the landing has them, to draw them only when something changed.</summary>
    private BaleCoreBuffer? _rustDrawn;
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
        _rows?.ForgetTitles();
        ForgetRustDrawing();
        _rustFocus = (-1, -1);
        _rustPressed = null;
    }

    /// <summary>The next drawing goes to the landing whatever it is; a title that is still read for the hero comes too late.</summary>
    private void ForgetRustDrawing()
    {
        _rustDrawn?.Dispose();
        _rustDrawn = null;
        _rustHeroVersion++;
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
        else if (_rows is { } rows)
        {
            var drawing = rows.Draw(_focus);
            if (_rustDrawn is { } drawn && drawing.Span.SequenceEqual(drawn.Span)) drawing.Dispose();
            else
            {
                _rustDrawn?.Dispose();
                _rustDrawn = drawing;
                rust.SetRows(drawing.Span, _focus.At.Row, _focus.At.Column);
            }
            rust.SetLandingState(RustUi.LandingState.Content);
        }
    }

    /// <summary>Focus rests on a card: its title, read for the hero, and in the library that title's logo.</summary>
    private async Task EnrichRustHeroAsync(RustUi rust, RequestCard card, CancellationToken token)
    {
#if DEBUG_SERVER
        if (DebugRequestsSample.Active) return;
#endif
        if (Session.Client is not { } client) return;
        var version = ++_rustHeroVersion;
        try
        {
            using var title = await client.Requests.LoadDetailAsync(card.Type, card.TmdbId, cancellationToken: token);
            Uri? logo = null;
            if (card.Library is { } library)
            {
                try
                {
                    logo = (await client.Detail.GetAsync(library)).LogoUrl;
                }
                catch (Exception ex) { Log.Error("Rust requests library artwork", ex); }
            }
            if (token.IsCancellationRequested || version != _rustHeroVersion || !ReferenceEquals(rust, _rust)
                || !ReferenceEquals(client, Session.Client)) return;
            using var hero = _rows?.SetTitle(card.Key, title, logo);
            if (hero is not null) rust.SetHero(hero.Span);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex) { Log.Error("Rust requests hero", ex); }
    }

    /// <summary>Fetches the pictures the landing asks for by their keys (a JSON array); one the rows don't have is answered at once.</summary>
    private void DeliverRustPictures(RustUi rust, string wanted, CancellationToken cancellation)
    {
        string[] keys;
        using (var parsed = JsonDocument.Parse(wanted))
            keys = parsed.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty).ToArray();
        var addresses = _rows?.Pictures(keys) ?? new Uri?[keys.Length];
        for (var i = 0; i < keys.Length; i++) _ = DeliverRustPictureAsync(rust, keys[i], addresses[i], cancellation);
    }

    /// <summary>A poster through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverRustPictureAsync(RustUi rust, string key, Uri? address, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (address is not null) path = await Artwork.CachedFileAsync(address);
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
        if (_rows is not null)
        {
            if (first) rust.FocusCard(0, 0);
            else rust.FocusCard(_focus.At.Row, _focus.At.Column);
        }
        return Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused;
    }

    /// <summary>The card with focus, as it stands at this moment.</summary>
    private RequestCard? RustCard() => _rows?.Card(_rustFocus.Row, _rustFocus.Card);

    /// <summary>Its row and itself, by the keys that a read again keeps; null without one.</summary>
    private (string Row, string Card)? RustCardKeys() =>
        _rows is { } rows && RustCard() is { } card ? (rows.Rows[_rustFocus.Row].Key, card.Key) : null;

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
            case VirtualKey.Enter or VirtualKey.Space or VirtualKey.GamepadA when RustCardKeys() is { } card:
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
        var card = !_longPress && RustCardKeys() == _rustPressed ? RustCard() : null;
        CancelPress();
        _rustPressed = null;
        if (card is not null) OpenCard(card);
        return true;
    }

    /// <summary>The hold elapsed on a Rust card: the action dialog for it.</summary>
    private void RustHoldElapsed()
    {
        if (_rust is null || _rustPressed is null || RustCardKeys() != _rustPressed) return;
        if (RustCard() is { } card) ShowActions(card);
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
                var flat = _rows is { } rows && first >= 0 && first < rows.Rows.Count && second >= 0
                    ? rows.Rows.Take(first).Sum(row => row.Cards) + second : -1;
                Host.FocusChanged(flat, text);
                // Only a move the viewer made: the page's own sends must not move the remembered card.
                if (!RustFocused || _leaving || RustCardKeys() is not { } moved) break;
                _focus = _focus.MovedTo(moved.Row, moved.Card, new(first, second), rust.ReturnSlot);
                break;
            case RustUi.LandingEventKind.Hero:
                if (_rows?.Card(first, second) is { } card && card.Key == text)
                    _ = EnrichRustHeroAsync(rust, card, _rustLife?.Token ?? CancellationToken.None);
                break;
            case RustUi.LandingEventKind.Button:
                OnRetry();
                break;
            case RustUi.LandingEventKind.WantPictures:
                DeliverRustPictures(rust, text, _rustLife?.Token ?? CancellationToken.None);
                break;
        }
    }
}
