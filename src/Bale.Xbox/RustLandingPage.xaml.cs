#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// The landings native/bale-ui draws (ui-pages.md B.1: Home, a library's Recommended, For You), for the debug switch
/// `rust-landing` (docs/debug-tools.md); BrowsePage otherwise. The same feeds and parameters as BrowsePage: this page
/// loads the rows, fetches artwork and the hero's ratings and credit, and keeps the shell's top bar and Back; Rust
/// draws the hero and the rows and moves focus. Not here: the card menu (long-press/Menu), the synopsis reader, a
/// library's partial-refill warning, Home's realtime refresh.
/// </summary>
public sealed partial class RustLandingPage : Page, IBackHandler, IRestoresFocus
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private enum Feed { Home, Library, ForYou }

    private readonly HomeFeedState _home = new();
    // Each row's remembered card (BrowseFocus identities), so that every row comes back where it was (FR-*).
    private readonly Dictionary<string, string> _rowFocus = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Uri> _pictures = new(StringComparer.Ordinal);
    private Feed _feed;
    private string? _libraryId;
    private string? _libraryScope;
    private string? _libraryTitle;
    private IReadOnlyList<MediaRow> _rows = Array.Empty<MediaRow>();
    private BrowseReturnTarget? _remembered;
    private bool _hasResult;
    private bool _loading;
    private ContainerVisual? _container;
    private DebugRustUi? _rust;
    private CancellationTokenSource? _life;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    private int _heroVersion;

    public RustLandingPage()
    {
        InitializeComponent();
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    internal bool DebugIsOpen => _rust is not null;

    internal bool IsHome => _feed == Feed.Home;

    /// <summary>Focus is in the page (not the shell's top bar).</summary>
    internal bool HasFocus => Host.FocusState != FocusState.Unfocused;

    public void RestoreFocus() => Host.Focus(FocusState.Programmatic);

    public bool OnBack()
    {
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        // Back from the page is the shell's (BK-1: another landing goes Home, Home asks to leave).
        return false;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        var parameter = e.Parameter as string ?? BrowsePage.HomeParameter;
        (_feed, _libraryId, _libraryScope, _libraryTitle) = e.Parameter is LibraryRecommendedEntry library
            ? (Feed.Library, library.LibraryId, library.MediaScope, library.Title)
            : (parameter == BrowsePage.ForYouParameter ? Feed.ForYou : Feed.Home, null, null, null);
        _rows = Array.Empty<MediaRow>();
        _remembered = null;
        _rowFocus.Clear();
        _hasResult = false;
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null) return;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = DebugRustUi.OpenLanding(compositor, _container, (float)Host.ActualWidth, (float)Host.ActualHeight, PixelScale,
            OnLandingEvent);
        ElementCompositionPreview.SetElementChildVisual(Host, _container);
        Host.Title = _feed switch { Feed.Library => _libraryTitle ?? "Library", Feed.ForYou => "For You", _ => "Home" };
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        if (_rust is null) return;
        // As BrowsePage's entry focus: the page takes focus, which also closes the tab's dropdown it was chosen from.
        _rust.SetFocused(false);
        Host.Focus(FocusState.Programmatic);
        _life = new CancellationTokenSource();
        if (_hasResult)
        {
            // Back from Detail: the rows kept, focus on the card left; Home reads its feed again quietly.
            ShowRows(_rust);
            if (_feed == Feed.Home) _ = LoadAsync(quiet: true);
            return;
        }
        _ = LoadAsync(quiet: false);
    }

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _loading = false;
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        _pictures.Clear();
        Host.Clear();
    }

    private async Task LoadAsync(bool quiet)
    {
        if (_rust is not { } rust || _life is not { } life || Session.Client is not { } client) return;
        var token = life.Token;
        if (_feed == Feed.Home)
        {
            await LoadHomeAsync(rust, client, quiet, token);
            return;
        }
        if (_loading) return;
        _loading = true;
        if (!quiet && _rows.Count == 0) rust.SetLandingState(DebugRustUi.LandingState.Loading);
        try
        {
            IReadOnlyList<MediaRow> rows;
            string? error = null;
            if (_feed == Feed.Library && _libraryId is { } libraryId)
            {
                var result = await client.Browse.LoadLibraryRecommendedAsync(libraryId, LayoutV2.LandingArtwork, _libraryScope, token);
                rows = result.Rows;
                error = result.Error;
            }
            else
            {
                rows = await client.Browse.LoadForYouAsync(LayoutV2.LandingArtwork);
            }
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !ReferenceEquals(client, Session.Client)) return;
            Apply(rust, rows, error);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error(_feed == Feed.Library ? $"Rust landing: library {_libraryId} load" : "Rust landing: For You load", ex);
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            // As BrowsePage: a page with rows keeps them.
            if (_rows.Count == 0) ShowError(rust, $"Couldn't load this page. {ex.Message}");
        }
        finally
        {
            _loading = false;
        }
    }

    /// <summary>BrowsePage.LoadHomeAsync's states (HomeFeedState): the skeleton, the rows, empty with Refresh, the error.</summary>
    private async Task LoadHomeAsync(DebugRustUi rust, SiloClient client, bool quiet, CancellationToken token)
    {
        var request = quiet ? _home.RequestRefresh() : _home.BeginLoad();
        if (request is null) return;
        if (_home.Status == HomeFeedStatus.Loading) rust.SetLandingState(DebugRustUi.LandingState.Loading);
        try
        {
            var empty = DebugServer.TakeHomeEmptyOrThrow();
            var rows = empty ? Array.Empty<MediaRow>() : await client.Browse.LoadHomeAsync(LayoutV2.LandingArtwork, token);
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !_home.Apply(request, rows)) return;
            Apply(rust, _home.Rows, null);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust) || !_home.Fail(request, ex)) return;
            Log.Error("Rust landing: Home load", ex);
            if (_home.Status == HomeFeedStatus.Error) ShowError(rust, _home.Error!);
        }
    }

    private void Apply(DebugRustUi rust, IReadOnlyList<MediaRow> rows, string? error)
    {
        _hasResult = true;
        _rows = rows.Where(row => row.Cards.Count > 0).ToList();
        if (_rows.Count > 0)
        {
            ShowRows(rust);
            return;
        }
        _remembered = null;
        if (_feed == Feed.Library && error is not null)
        {
            // TvLibraryDetailScreen.kt.RecommendedTab: an incomplete empty scope is an error, not an empty library.
            ShowError(rust, error);
            return;
        }
        if (_feed == Feed.ForYou)
        {
            // TvRecommendationsScreen.kt: only a successful, empty feed chooses the inline Watchlist, after entry.
            _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
            {
                if (ReferenceEquals(rust, _rust) && _rows.Count == 0) ShellPage.Current?.ShowForYouWatchlistFallback(this);
            });
        }
        // BrowsePage.ShowEmpty's texts.
        var (title, message, button) = _feed switch
        {
            Feed.ForYou => ("No recommendations yet", "Watch a few titles and check back.", (string?)null),
            Feed.Library => ($"{_libraryTitle} is empty.", string.Empty, null),
            _ => (HomeFeedback.EmptyTitle, HomeFeedback.EmptyMessage, HomeFeedback.RefreshLabel),
        };
        rust.SetLandingState(DebugRustUi.LandingState.Empty, title, message, button);
        Host.Clear();
    }

    private void ShowError(DebugRustUi rust, string message)
    {
        _remembered = null;
        rust.SetLandingState(DebugRustUi.LandingState.Error, message, null, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    /// <summary>The rows to Rust, each on its remembered card and focus on the remembered one (else the first).</summary>
    private void ShowRows(DebugRustUi rust)
    {
        var prefs = MenuCardOverlays.Current;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false,
            LayoutV2.Tokens.Poster.Width, XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p);
        var rows = _rows.Select(row => RustLandingItems.Row(row, card =>
            row.Shape == CardShape.Poster && !card.IsCollection ? Badges(card, prefs, metrics) : Array.Empty<RustGridBadge>())).ToList();
        _pictures.Clear();
        foreach (var card in _rows.SelectMany(row => row.Cards))
            foreach (var uri in new[] { card.ImageUrl, card.BackdropUrl, card.LogoUrl })
                if (uri is not null) _pictures[uri.ToString()] = uri;
        var focus = RustLandingItems.Focus(_rows, _remembered);
        rust.SetRows(RustLandingItems.Json(rows, metrics, prefs?.Preset ?? CardOverlayPreset.Classic), -1, -1);
        // Every row back on its own card first (FR-*), then the focused one.
        for (var i = 0; i < _rows.Count; i++)
        {
            if (!_rowFocus.TryGetValue(_rows[i].Id, out var key)) continue;
            var column = ColumnOf(_rows[i], key);
            if (column > 0) rust.FocusCard(i, column);
        }
        if (focus is { } at) rust.FocusCard(at.Row, at.Column);
        else if (_rows.Count > 0) rust.FocusCard(0, ColumnOf(_rows[0], _rowFocus.GetValueOrDefault(_rows[0].Id)));
        rust.SetLandingState(DebugRustUi.LandingState.Content);
        Host.SetItems(Array.Empty<string>(), append: false);
    }

    private static int ColumnOf(MediaRow row, string? key)
    {
        if (key is null) return 0;
        if (key == BrowseFocus.ExploreAllKey) return row.OffersExploreAll ? row.Cards.Count : 0;
        for (var i = 0; i < row.Cards.Count; i++)
            if (BrowseFocus.CardKey(row, row.Cards[i]) == key) return i;
        return 0;
    }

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

    private MediaCard? CardAt(int row, int column) =>
        row >= 0 && row < _rows.Count && column >= 0 && column < _rows[row].Cards.Count ? _rows[row].Cards[column] : null;

    private void OnLandingEvent(DebugRustUi.LandingEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        switch (kind)
        {
            case DebugRustUi.LandingEventKind.Activate:
                Open(first, second, text);
                break;
            case DebugRustUi.LandingEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.LandingPicture(key, null);
                }
                break;
            case DebugRustUi.LandingEventKind.Focus:
                if (first >= 0 && RustLandingItems.Target(_rows, first, second) is { } target)
                {
                    _remembered = target;
                    _rowFocus[target.SectionId] = target.ItemId;
                }
                Host.FocusChanged(first < 0 ? -1 : 0, text);
                break;
            case DebugRustUi.LandingEventKind.Hero:
                if (CardAt(first, second) is { ContentId: var id } card && id == text) _ = EnrichAsync(rust, first, second, card, life.Token);
                break;
            case DebugRustUi.LandingEventKind.Button:
                _ = LoadAsync(quiet: false);
                break;
        }
    }

    /// <summary>BrowsePage.OpenCard: Explore all to its grid, a collection to its Collection grid, a title to Detail.</summary>
    private void Open(int row, int column, string id)
    {
        if (Session.Client is not { } client || row < 0 || row >= _rows.Count || ShellPage.Current is not { } shell) return;
        var section = _rows[row];
        if (column == section.Cards.Count && section.OffersExploreAll && section.ExploreSource is { } explore)
        {
            shell.Frame.Navigate(GridPages.For(explore), new CatalogGridEntry(explore, client));
            return;
        }
        if (CardAt(row, column) is not { } card || card.ContentId != id) return;
        if (card.Collection is { } collection)
        {
            var source = _libraryId is { } libraryId
                ? LibraryCatalogSource.Collection(libraryId, _libraryScope, collection.ToLibraryCollection(card.Title, card.ImageUrl), client.LibraryBrowse)
                : LibraryCatalogSource.Collection(collection.LibraryId ?? string.Empty, null, collection.ToLibraryCollection(card.Title, card.ImageUrl), client.LibraryBrowse);
            shell.Frame.Navigate(GridPages.For(source), new CatalogGridEntry(source, client));
            return;
        }
        shell.OpenLandingDetail(card.ContentId, card.Type);
    }

    /// <summary>
    /// BrowsePage.ShowDetailLineAsync and PrefetchAround: the title's ratings and credit (an episode's from its series)
    /// once its detail has loaded, and the neighbours' details warmed for the next rests and the page a press opens.
    /// </summary>
    private async Task EnrichAsync(DebugRustUi rust, int row, int column, MediaCard card, CancellationToken token)
    {
        if (Session.Client is not { } client) return;
        var version = ++_heroVersion;
        var cards = _rows[row].Cards;
        for (var i = Math.Max(0, column - 2); i <= Math.Min(cards.Count - 1, column + 2); i++)
        {
            var neighbour = cards[i];
            // A collection card's id names no title (TvSkylineSectionFeed.kt fetchDetail).
            if (!neighbour.IsCollection) client.Detail.Preload(neighbour.ContentId);
            if (neighbour.Type == "episode" && neighbour.SeriesId is { } series) client.Detail.Preload(series);
        }
        if (card.IsCollection) return;
        try
        {
            var detail = await client.Detail.GetAsync(card.ContentId);
            if (token.IsCancellationRequested || version != _heroVersion || !ReferenceEquals(rust, _rust)) return;
            rust.SetHero(RustLandingItems.HeroJson(card.ContentId, RustLandingItems.Enriched(card, detail)));
            if (detail.SeriesEntry is { } entry)
            {
                var parent = await client.Detail.GetAsync(entry.SeriesId);
                if (token.IsCancellationRequested || version != _heroVersion || !ReferenceEquals(rust, _rust) || !parent.IsSeries) return;
                rust.SetHero(RustLandingItems.HeroJson(card.ContentId, RustLandingItems.Enriched(card, detail, parent)));
            }
        }
        catch (Exception)
        {
            // Keep what the card showed when its detail is unavailable, as BrowsePage does.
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
            Log.Error("Rust landing artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.LandingPicture(key, path);
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        _leaving = false;
        // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // TB-2: Up from the first row (or a state's button) enters the selected tab, whose dropdown opens as
                // from BrowsePage.
                ShellPage.Current?.FocusSelectedTab();
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack → ShellPage.OnBack → BK-1).
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
#endif
