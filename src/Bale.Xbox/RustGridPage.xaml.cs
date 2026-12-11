#if DEBUG_SERVER
using System.Text.Json;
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
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Watch History drawn by native/bale-ui's grid page (ui-pages.md B.2 item 2), for the debug switch `rust-grid`
/// (docs/debug-tools.md); CatalogGridPage otherwise. The same source, results and return card as CatalogGridPage: this
/// page loads, pages and fetches artwork, Rust draws and moves focus.
/// </summary>
public sealed partial class RustGridPage : Page, IBackHandler, IRestoresFocus
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private static readonly ArtworkWidths GridArtwork = ArtworkWidths.Tv1080 with { Poster = 276 };

    // Picture keys (content ids) to their artwork: what the open page may ask for.
    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private CatalogGridEntry? _entry;
    private ContainerVisual? _container;
    private DebugRustUi? _rust;
    private CancellationTokenSource? _life;
    private int _sent;
    // While the list reloads and pages to the return card: Rust's focus (on its first card until then) isn't the card to
    // come back to.
    private bool _restoring;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;

    public RustGridPage()
    {
        InitializeComponent();
        AccentGradient.Attach(Root);
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
        Host.SizeChanged += OnHostSizeChanged;
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    internal bool DebugIsOpen => _rust is not null;

    public void RestoreFocus() => Host.Focus(FocusState.Programmatic);

    public bool OnBack()
    {
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        if (_leaving || _rust is null) return false;
        // A Back that came without a key, such as a TV remote's.
        return _rust.Key(VirtualKey.Escape, down: true, repeat: false) == DebugRustUi.KeyReply.Handled;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _entry = e.Parameter as CatalogGridEntry;
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is not null || _entry is not { } entry) return;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = DebugRustUi.OpenGrid(compositor, _container, (float)Host.ActualWidth, (float)Host.ActualHeight, PixelScale,
            entry.Source.Title, OnGridEvent);
        ElementCompositionPreview.SetElementChildVisual(Host, _container);
        Host.Title = entry.Source.Title;
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        RestoreFocus();
        if (_rust is null) return;
        _life = new CancellationTokenSource();
        if (!entry.IsCurrent(Session.Client))
        {
            var unavailable = MediaGridEmptyState.RowUnavailable;
            _rust.SetState(DebugRustUi.GridState.Empty, unavailable.Title, unavailable.Body);
            return;
        }
        await RefreshAsync(_rust, _life.Token);
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _entry?.Results.StopLoading();
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        _pictures.Clear();
        Host.Clear();
        _sent = 0;
    }

    /// <summary>
    /// Loads the list afresh, as CatalogGridPage's personal grids do on every visit (a return from Detail drops what
    /// changed there), then pages until the return card is found and puts focus on it.
    /// </summary>
    private async Task RefreshAsync(DebugRustUi rust, CancellationToken cancellation)
    {
        if (_entry is not { } entry) return;
        _restoring = true;
        try
        {
            rust.SetState(DebugRustUi.GridState.Loading);
            await LoadAsync(rust, entry.Results.Begin(), cancellation);
            while (!cancellation.IsCancellationRequested && entry.ReturnItemId is { } target
                && !entry.Results.Items.Any(card => card.ContentId == target) && entry.Results.BeginMore() is { } next)
            {
                await LoadAsync(rust, next, cancellation);
            }
        }
        finally
        {
            _restoring = false;
        }
        if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust) || entry.Results.Items.Count == 0) return;
        var items = entry.Results.Items;
        var index = entry.ReturnItemId is { } id ? IndexOf(items, id) : -1;
        if (index < 0) index = Math.Clamp(entry.ReturnItemIndex, 0, items.Count - 1);
        if (index > 0) rust.FocusItem(index);
    }

    private async Task LoadAsync(DebugRustUi rust, CatalogGridRequest request, CancellationToken cancellation)
    {
        if (_entry is not { } entry) return;
        if (request.Append) rust.SetMore(DebugRustUi.GridMore.Loading);
        try
        {
            var page = await entry.Source.LoadPageAsync(entry.Client.Browse, GridArtwork, request.Continuation, cancellation);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !entry.Results.Apply(request, page)) return;
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested)
        {
            return;
        }
        catch (Exception ex)
        {
            Log.Error("Rust grid load", ex);
            if (cancellation.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !entry.Results.Fail(request)) return;
        }
        Show(rust, entry, request.Append);
    }

    /// <summary>Gives Rust the items it hasn't had and the state of the results.</summary>
    private void Show(DebugRustUi rust, CatalogGridEntry entry, bool append)
    {
        var results = entry.Results;
        if (!append) _sent = 0;
        if (results.Error is not null && !append)
        {
            rust.SetState(DebugRustUi.GridState.Error, "Couldn't load watch history.");
            return;
        }
        var fresh = results.Items.Skip(_sent).ToList();
        if (fresh.Count > 0 || _sent == 0)
        {
            foreach (var card in fresh)
                if (card.ImageUrl is { } uri) _pictures[card.ContentId] = uri;
            var prefs = MenuCardOverlays.Current;
            var metrics = Metrics(prefs);
            var items = fresh.Select(card => RustGridItems.From(card, Badges(card, prefs, metrics))).ToList();
            rust.SetItems(RustGridItems.Json(items, metrics, prefs?.Preset ?? CardOverlayPreset.Classic), _sent > 0);
            Host.SetItems(items.Select(item => item.Name), _sent > 0);
            _sent = results.Items.Count;
        }
        if (results.Items.Count == 0)
        {
            var empty = entry.Source is HistoryCatalogSource history ? history.EmptyState : MediaGridEmptyState.RowUnavailable;
            rust.SetState(DebugRustUi.GridState.Empty, empty.Title, empty.Body);
        }
        else
        {
            rust.SetState(DebugRustUi.GridState.Content);
        }
        rust.SetMore(results.LoadMoreError is not null ? DebugRustUi.GridMore.Failed
            : results.IsLoading ? DebugRustUi.GridMore.Loading : DebugRustUi.GridMore.Idle);
    }

    // The badge preset's metrics at the poster card's width, as CardOverlayLayer measures them; null without badges.
    private CardOverlayMetrics? Metrics(CardOverlayPreferences? prefs) => prefs is not null
        ? CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false, LayoutV2.Tokens.Poster.Width,
            XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p)
        : null;

    private static IReadOnlyList<RustGridBadge> Badges(MediaCard card, CardOverlayPreferences? prefs, CardOverlayMetrics? metrics)
    {
        if (prefs is null || metrics is not { } m) return Array.Empty<RustGridBadge>();
        var uppercase = m.Uppercase;
        return prefs.Resolve(card.OverlayValues).Select(badge =>
        {
            var (fill, ink, edge) = CardOverlayLayer.ColorsFor(prefs, badge);
            return new RustGridBadge(badge.Position, RustGridItems.BadgeText(badge, prefs.Preset, uppercase),
                RustGridItems.Argb(fill), RustGridItems.Argb(ink), RustGridItems.Argb(edge));
        }).ToList();
    }

    private static int IndexOf(IReadOnlyList<MediaCard> items, string id)
    {
        for (var i = 0; i < items.Count; i++)
            if (items[i].ContentId == id) return i;
        return -1;
    }

    private void OnGridEvent(DebugRustUi.GridEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _entry is not { } entry || _life is not { } life) return;
        switch (kind)
        {
            case DebugRustUi.GridEventKind.Activate:
                var items = entry.Results.Items;
                if (first < 0 || first >= items.Count || items[first].ContentId != text) return;
                entry.ReturnItemId = text;
                entry.ReturnItemIndex = first;
                (ShellPage.Current?.Frame ?? Frame).Navigate(typeof(DetailPage), new DetailLoadingEntry(text, items[first].Type));
                break;
            case DebugRustUi.GridEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.Picture(key, null);
                }
                break;
            case DebugRustUi.GridEventKind.Focus:
                if (!_restoring && first >= 0 && first < entry.Results.Items.Count)
                {
                    entry.ReturnItemIndex = first;
                    entry.ReturnItemId = entry.Results.Items[first].ContentId;
                }
                Host.FocusChanged(first, text);
                break;
            case DebugRustUi.GridEventKind.NearEnd:
                if (entry.Results.BeginMore() is { } more) _ = LoadAsync(rust, more, life.Token);
                break;
            case DebugRustUi.GridEventKind.Retry:
                _ = RefreshAsync(rust, life.Token);
                break;
            case DebugRustUi.GridEventKind.RetryMore:
                if (entry.Results.BeginMore(retry: true) is { } again) _ = LoadAsync(rust, again, life.Token);
                break;
        }
    }

    // Artwork's disk cache, as the XAML cards use it; Rust decodes the file at the size it draws.
    private async Task DeliverPictureAsync(DebugRustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        try
        {
            path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust grid artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.Picture(key, path);
    }

    private void OnHostSizeChanged(object sender, SizeChangedEventArgs e) =>
        _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        _leaving = false;
        // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // Up from the first row: the top bar's Back, as on CatalogGridPage. Its Down comes back to Host (BackBar
                // remembers it), where Rust still has its card.
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack), by way of OnBack.
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        // A press that leaves belongs to Bale to its end.
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
#endif
