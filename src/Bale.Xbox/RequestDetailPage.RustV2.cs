using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Requests;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Request Detail drawn by native/bale-ui's Detail page in Host (ui-pages.md B.2 item 11, behavior-spec PM-Req):
/// Detail's hero and info box, the request's action row and one More like this rail. The Rust page draws and moves
/// focus itself. A failed open shows the error state (RustPageFailure, behavior-spec ST-6).
/// </summary>
public sealed partial class RequestDetailPage : IRustSurface
{
    private static RequestDetailPage? s_shown;

    private readonly Dictionary<string, Uri> _rustPictures = new(StringComparer.Ordinal);
    private RustPageFailure _failure = null!;
    private RustUi? _rust;
    private ContainerVisual? _rustContainer;
    private RustPageLayer? _rustLayer;
    private CancellationTokenSource? _rustLife;
    private IReadOnlyList<RequestTitle> _rustCards = Array.Empty<RequestTitle>();
    private IReadOnlyList<RequestAction> _rustActions = Array.Empty<RequestAction>();
    private string _rustState = "loading";
    private string? _rustAlert;
    private string _rustFocus = "none";
    private string? _rustCard;
    private bool _rustRestored;
    private bool _rustWaitingForSize;
    private bool _rustEventsAttached;

    RustPageLayer? IRustSurface.RustLayer => _rustLayer;

    private static float RustPixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, () =>
        {
            _needFocus = true;
            OpenRust();
            // A first load that failed with the page closed: read again, so the page shows its content or its error.
            if (_state is null && _rust is not null) _ = LoadAsync();
        });
        Host.Title = "Request detail";
        Host.SizeChanged += OnRustHostSize;
        Host.KeyDown += OnRustHostKey;
        Host.KeyUp += OnRustHostKeyUp;
        Host.GotFocus += OnRustHostFocus;
        Host.LostFocus += OnRustHostBlur;
        Reader.Dismissed += () => { if (_rust is not null) Host.Focus(FocusState.Programmatic); };
    }

    /// <summary>Opens the Rust page (again, after a page pushed over this one took bale_ui); on a failure the error state
    /// shows with Retry.</summary>
    private void OpenRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (_rust is not null || !_active || _failure.IsShown) return;
        if (Root.ActualWidth < 1 || Root.ActualHeight < 1)
        {
            // Before layout: open on the first real size; only a real open failure shows the failure state.
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                Root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        Host.Visibility = Visibility.Visible;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        var container = _rustContainer;
        _rust = RustPageFailure.Open(() => RustUi.OpenDetail(compositor, container, (float)Root.ActualWidth,
            (float)Root.ActualHeight, RustPixelScale, OnRustEvent));
        if (_rust is null)
        {
            CloseRust();
            _failure.Show();
            return;
        }
        _rustLayer = RustPageLayer.Attach(Host, _rustContainer);
        _rustLife = new CancellationTokenSource();
        _rustState = "loading";
        _rustRestored = false;
        _rust.SetFocused(false);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        _rustEventsAttached = true;
        s_shown = this;
        Host.Focus(FocusState.Programmatic);
        if (_state is not null) ShowRust();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (!_active) return;
        OpenRust();
        FocusTarget();
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            Root.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
        if (ReferenceEquals(s_shown, this)) s_shown = null;
        if (_rustEventsAttached)
        {
            Application.Current.Suspending -= OnRustSuspending;
            Application.Current.Resuming -= OnRustResuming;
            _rustEventsAttached = false;
        }
        _rustLife?.Cancel();
        _rustLife?.Dispose();
        _rustLife = null;
        _rustLayer?.Detach();
        _rustLayer = null;
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustPictures.Clear();
        Host.Clear();
        Host.Visibility = Visibility.Collapsed;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void OnRustHostSize(object sender, SizeChangedEventArgs e) =>
        _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustPixelScale);

    private void OnRustHostFocus(object sender, RoutedEventArgs e) => _rust?.SetFocused(true);

    private void OnRustHostBlur(object sender, RoutedEventArgs e) => _rust?.SetFocused(false);

    /// <summary>The page as the state has it now: hero, action row, rail; focus stays where the Rust page has it.</summary>
    private void ShowRust()
    {
        if (_rust is not { } rust || _state is not { } state) return;
        var shown = state with { IsSubmitting = _submitting, IsCancelling = _cancelling };
        _rustActions = shown.Actions;
        _rustCards = shown.Recommendations;
        _rustPictures.Clear();
        var rail = RustRequestDetailItems.Rail(_rustCards);
        var json = RustDetailItems.Json(RustRequestDetailItems.Hero(shown, _rustAlert), RustRequestDetailItems.Actions(shown),
            rail.Shown ? new[] { rail } : Array.Empty<RustDetailSection>(), null, CardOverlayPreset.Classic,
            url => RustUi.PictureKey(_rustPictures, url));
        // A return (Back from a title opened here, or bale_ui given back by a page pushed over this one) puts focus back
        // once: on its card, else on its action; else the Rust page's entry (PM-Req-1).
        var (section, column) = (-1, -1);
        var action = -1;
        if (!_rustRestored)
        {
            _rustRestored = true;
            var key = _rustCard ?? (_restoring ? _entry?.RecommendationKey : null);
            var at = _focusArea == "recommendations" && key is not null ? _rustCards.ToList().FindIndex(card => card.Key == key) : -1;
            if (at >= 0) (section, column) = (0, at);
            else action = RustActionIndex(_focusArea);
        }
        rust.SetDetail(json, section, column);
        if (action >= 0) rust.FocusAction(action);
        rust.SetDetailState(RustUi.DetailState.Content);
        _rustState = "content";
        Host.SetItems(Array.Empty<string>(), append: false);
    }

    /// <summary>The row's index of the action <paramref name="area"/> names (primary, cancel, follow); -1 if not there.</summary>
    private int RustActionIndex(string area)
    {
        for (var i = 0; i < _rustActions.Count; i++)
        {
            if (RustArea(_rustActions[i].Kind) == area && _rustActions[i].Focusable) return i;
        }
        return -1;
    }

    private static string RustArea(RequestActionKind kind) => kind switch
    {
        RequestActionKind.Cancel => "cancel",
        RequestActionKind.Follow => "follow",
        _ => "primary",
    };

    /// <summary>A failed first load: the standard error with Retry (ST-2).</summary>
    private void ShowRustError(string message)
    {
        if (_rust is not { } rust) return;
        rust.SetDetailState(RustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        _rustState = "error";
        Host.Clear();
    }

    private void OnRustEvent(RustUi.DetailEventKind kind, int first, int second, string text, RustDetailSubject subject)
    {
        if (_rust is not { } rust || _rustLife is not { } life) return;
        switch (kind)
        {
            case RustUi.DetailEventKind.Card:
                OpenRustCard(second);
                break;
            case RustUi.DetailEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                    {
                        if (_rustPictures.TryGetValue(key, out var uri)) _ = DeliverRustPictureAsync(rust, key, uri, life.Token);
                        else rust.DetailPicture(key, null);
                    }
                break;
            case RustUi.DetailEventKind.Focus:
                OnRustFocus(first, second, subject.Name);
                break;
            case RustUi.DetailEventKind.Action:
                OnRustAction(text);
                break;
            case RustUi.DetailEventKind.Synopsis:
                OpenRustReader();
                break;
            case RustUi.DetailEventKind.Button:
                rust.SetDetailState(RustUi.DetailState.Loading);
                _rustState = "loading";
                _needFocus = true;
                _ = LoadAsync();
                break;
        }
    }

    private void OnRustFocus(int first, int second, string name)
    {
        if (first == -5)
        {
            // PM-Req-1: nothing on the page takes focus; the back bar does.
            _rustFocus = "backbar";
            BackBar.FocusFor(this);
            return;
        }
        Host.FocusChanged(first < -1 ? -1 : 0, name);
        if (first >= 0 && second >= 0 && second < _rustCards.Count)
        {
            _rustCard = _rustCards[second].Key;
            _focusArea = "recommendations";
            _rustFocus = "card " + second;
        }
        else if (first == -1 && second >= 0 && second < _rustActions.Count)
        {
            _focusArea = RustArea(_rustActions[second].Kind);
            _rustFocus = "action " + second + " " + RustRequestDetailItems.Kind(_rustActions[second].Kind);
        }
        else if (first == -2)
        {
            _focusArea = "synopsis";
            _rustFocus = "synopsis";
        }
        else if (first == -3) _rustFocus = "retry";
    }

    /// <summary>The action row's Select (PM-Req-3): the page's own handlers send every request.</summary>
    private void OnRustAction(string kind)
    {
        switch (kind)
        {
            case "request" or "request-again" or "open":
                OnPrimaryClick();
                break;
            case "cancel":
                OnCancelClick();
                break;
            case "follow":
                OnFollowClick();
                break;
        }
    }

    /// <summary>PM-Req-4: a title in the library opens its Detail page, else its Request Detail (pushed).</summary>
    private void OpenRustCard(int column)
    {
        if (column < 0 || column >= _rustCards.Count) return;
        var card = _rustCards[column];
        _rustCard = card.Key;
        _focusArea = "recommendations";
        if (card.LibraryItemToOpen is { } library) DetailRoute.Navigate(Frame, library);
        else Frame.Navigate(typeof(RequestDetailPage), new RequestDetailEntry(card.MediaType, card.TmdbId));
    }

    /// <summary>Detail's synopsis reader (PM-Movie-2) on the request title's text.</summary>
    private void OpenRustReader()
    {
        if (_state is not { } state || Reader.IsOpen) return;
        var detail = state.Detail;
        var text = LayoutV2Editorial.MetadataText(HeroMetadata.FromRequest(detail));
        var content = new SynopsisReaderContent(detail.Title ?? string.Empty, string.IsNullOrWhiteSpace(text) ? null : text, null,
            string.IsNullOrWhiteSpace(detail.Overview) ? null : detail.Overview);
        if (content.Synopsis is null) return;
        Reader.ShowReader(content, () => Host.Focus(FocusState.Programmatic));
    }

    private async Task DeliverRustPictureAsync(RustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        var cached = false;
        try
        {
            path = await Artwork.CachedFileAsync(uri, out cached);
        }
        catch (Exception ex)
        {
            Log.Error("Rust request detail artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.DetailPicture(key, path, cached);
    }

    private void OnRustHostKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                // TB-9: Up from the first zone goes to the back bar; Down from it comes back (BackBar.TryDirection).
                BackBar.FocusFor(this);
                e.Handled = true;
                break;
        }
    }

    private void OnRustHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    /// <summary>Focus for the Rust page: its host (the Rust page keeps its own focus inside).</summary>
    private void FocusRust()
    {
        if (_rust is null) return;
        if (!Reader.IsOpen) Host.Focus(FocusState.Programmatic);
        _needFocus = false;
    }

    /// <summary>The page's readout for GET /rust-requests: state, the row, focus and what is in flight.</summary>
    internal static string? RustStats()
    {
        if (s_shown is not { _rust: not null } page) return null;
        static string Describe(RequestAction action) =>
            $"{RustRequestDetailItems.Kind(action.Kind)} \"{action.Label}\"{(action.Icon is { } icon ? " " + icon : string.Empty)}";
        var actions = page._rustActions;
        var primary = actions.Count > 0 ? Describe(actions[0]) : "none";
        var second = actions.Count > 1 ? Describe(actions[1]) : "none";
        return $"state={page._rustState} primary={primary} second={second} focus={page._rustFocus} "
            + $"submitting={page._submitting} cancelling={page._cancelling} following={page._following} "
            + $"rail={page._rustCards.Count} alert={(page._rustAlert is { } alert ? "\"" + alert + "\"" : "none")}";
    }
}
