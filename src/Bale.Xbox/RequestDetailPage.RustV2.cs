#if DEBUG_SERVER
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
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-requests` (docs/debug-tools.md): Request Detail drawn by native/bale-ui's Detail page
/// (ui-pages.md B.2 item 11, behavior-spec PM-Req): Detail's hero and info box, the request's action row and one More
/// like this rail. This page keeps the data, every server call (Request, Cancel, Notify), the back bar, the synopsis
/// reader and navigation; its XAML layout stays collapsed under the Rust page, which draws and moves focus itself.
/// </summary>
public sealed partial class RequestDetailPage : IRustSurface
{
    private static RequestDetailPage? s_shown;

    private readonly Dictionary<string, Uri> _rustPictures = new(StringComparer.Ordinal);
    private DebugRustUi? _rust;
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private RustPageLayer? _rustLayer;
    private SkylineModalDialog? _rustReader;
    private CancellationTokenSource? _rustLife;
    private IReadOnlyList<RequestTitle> _rustCards = Array.Empty<RequestTitle>();
    private IReadOnlyList<RequestAction> _rustActions = Array.Empty<RequestAction>();
    private string _rustState = "loading";
    private string? _rustAlert;
    private string _rustFocus = "none";
    private string? _rustCard;
    private bool _rustRestored;

    RustPageLayer? IRustSurface.RustLayer => _rustLayer;

    private static float RustPixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>
    /// With rust-requests on, puts the Rust page's host under the back bar and collapses the XAML layout (from the
    /// constructor, so that the host is laid out by Loaded).
    /// </summary>
    private void PrepareRust()
    {
        if (!DebugRustRequests.Enabled) return;
        var host = new RustGridHost
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            IsTabStop = true,
            UseSystemFocusVisuals = false,
            XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
        };
        _rustHost = host;
        Root.Children.Insert(0, host);
        host.SizeChanged += OnRustHostSize;
        host.KeyDown += OnRustHostKey;
        host.KeyUp += OnRustHostKeyUp;
        host.GotFocus += OnRustHostFocus;
        host.LostFocus += OnRustHostBlur;
        _rustReader = new SkylineModalDialog();
        Root.Children.Add(_rustReader);
        _rustReader.Dismissed += () => { if (_rust is not null) _rustHost?.Focus(FocusState.Programmatic); };
        foreach (var element in new UIElement[] { Wash, ArtBox, PageScroller, LoadingOwner, ErrorPanel })
            element.Visibility = Visibility.Collapsed;
    }

    /// <summary>Opens the Rust page (again, after a page pushed over this one took bale_ui); false without rust-requests,
    /// or when it can't open (the XAML page takes over).</summary>
    private bool OpenRust()
    {
        if (_rustHost is not { } host) return false;
        if (_rust is { IsOpen: false }) CloseRust();
        if (_rust is not null) return true;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        _rust = DebugRustUi.OpenDetail(compositor, _rustContainer, (float)host.ActualWidth, (float)host.ActualHeight,
            RustPixelScale, OnRustEvent);
        if (_rust is null)
        {
            // Logged by OpenDetail; the XAML page takes over.
            _rustContainer.Dispose();
            _rustContainer = null;
            Root.Children.Remove(host);
            if (_rustReader is { } reader) Root.Children.Remove(reader);
            _rustHost = null;
            _rustReader = null;
            Wash.Visibility = ArtBox.Visibility = Visibility.Visible;
            return false;
        }
        _rustLayer = RustPageLayer.Attach(host, _rustContainer);
        host.Title = "Request detail";
        _rustLife = new CancellationTokenSource();
        _rustState = "loading";
        _rustRestored = false;
        _rust.SetFocused(false);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        s_shown = this;
        host.Focus(FocusState.Programmatic);
        if (_state is not null) ShowRust();
        return true;
    }

    private void CloseRust()
    {
        if (ReferenceEquals(s_shown, this)) s_shown = null;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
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
        _rustHost?.Clear();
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
            url => DebugRustUi.PictureKey(_rustPictures, url));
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
        rust.SetDetailState(DebugRustUi.DetailState.Content);
        _rustState = "content";
        _rustHost?.SetItems(Array.Empty<string>(), append: false);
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
        rust.SetDetailState(DebugRustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        _rustState = "error";
        _rustHost?.Clear();
    }

    /// <summary>A failed action's message, last on the details line until the next action (PM-Req-3).</summary>
    private bool ShowRustNotice(string? message)
    {
        if (_rust is null) return false;
        _rustAlert = string.IsNullOrEmpty(message) ? null : message;
        ShowRust();
        return true;
    }

    private void OnRustEvent(DebugRustUi.DetailEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _rustLife is not { } life) return;
        switch (kind)
        {
            case DebugRustUi.DetailEventKind.Card:
                OpenRustCard(second);
                break;
            case DebugRustUi.DetailEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                    {
                        if (_rustPictures.TryGetValue(key, out var uri)) _ = DeliverRustPictureAsync(rust, key, uri, life.Token);
                        else rust.DetailPicture(key, null);
                    }
                break;
            case DebugRustUi.DetailEventKind.Focus:
                OnRustFocus(first, second, text);
                break;
            case DebugRustUi.DetailEventKind.Action:
                OnRustAction(text);
                break;
            case DebugRustUi.DetailEventKind.Synopsis:
                OpenRustReader();
                break;
            case DebugRustUi.DetailEventKind.Button:
                rust.SetDetailState(DebugRustUi.DetailState.Loading);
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
        _rustHost?.FocusChanged(first < -1 ? -1 : 0, name);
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

    /// <summary>The action row's Select (PM-Req-3): the XAML page's own handlers send every request.</summary>
    private void OnRustAction(string kind)
    {
        switch (kind)
        {
            case "request" or "request-again" or "open":
                OnPrimaryClick(this, new RoutedEventArgs());
                break;
            case "cancel":
                OnCancelClick(this, new RoutedEventArgs());
                break;
            case "follow":
                OnFollowClick(this, new RoutedEventArgs());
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
        if (card.LibraryItemToOpen is { } library) DetailRoute.Navigate(Frame, library, card.MediaType, library);
        else Frame.Navigate(typeof(RequestDetailPage), new RequestDetailEntry(card.MediaType, card.TmdbId));
    }

    /// <summary>Detail's synopsis reader (PM-Movie-2) on the request title's text.</summary>
    private void OpenRustReader()
    {
        if (_state is not { } state || _rustReader is not { } reader || reader.IsOpen) return;
        var detail = state.Detail;
        var text = LayoutV2Editorial.MetadataText(HeroMetadata.FromRequest(detail));
        var content = new SynopsisReaderContent(detail.Title ?? string.Empty, string.IsNullOrWhiteSpace(text) ? null : text, null,
            string.IsNullOrWhiteSpace(detail.Overview) ? null : detail.Overview);
        if (content.Synopsis is null) return;
        reader.ShowReader(content, () => _rustHost?.Focus(FocusState.Programmatic));
    }

    private async Task DeliverRustPictureAsync(DebugRustUi rust, string key, Uri uri, CancellationToken cancellation)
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
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // TB-9: Up from the first zone goes to the back bar; Down from it comes back (BackBar.TryDirection).
                BackBar.FocusFor(this);
                e.Handled = true;
                break;
        }
    }

    private void OnRustHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    /// <summary>Back closes the reader first.</summary>
    private bool RustBack() => _rust is not null && _rustReader?.Dismiss() == true;

    /// <summary>Focus for the Rust page: its host (the Rust page keeps its own focus inside).</summary>
    private bool FocusRust()
    {
        if (_rust is null || _rustHost is null) return false;
        if (_rustReader?.IsOpen != true) _rustHost.Focus(FocusState.Programmatic);
        _needFocus = false;
        return true;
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
#endif
