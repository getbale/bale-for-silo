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
/// The landings (ui-pages.md B.1: Home, a library's Recommended, For You), drawn by native/bale-ui; the only landing page
/// since the XAML BrowsePage was deleted (a failed open shows the ST-6 error state, RustPageFailure). This page loads the
/// rows, fetches artwork and the hero's ratings and credit, and keeps the shell's top bar and Back; Rust draws the hero
/// and the rows and moves focus. The card menu, its synopsis reader and a library's partial-refill warning are XAML over
/// the Rust page (RustLandingPage.Menu.cs); Home keeps HomeFeedState's quiet refreshes, retries and the events socket's
/// realtime reads, as the XAML page did.
/// </summary>
public sealed partial class RustLandingPage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    /// <summary>Home rests once its rows have been shown, and no button pressed, for this long (Rav1gPrewarm.ForHome).</summary>
    private const long HomeRestMs = 2000;

    private enum Feed { Home, Library, ForYou }

    private readonly HomeFeedState _home = new();
    // Each row's remembered card (BrowseFocus identities), so that every row comes back where it was (FR-*).
    private readonly Dictionary<string, (string Key, int Slot)> _rowFocus = new(StringComparer.Ordinal);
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

    private RustPageLayer? _layer;

    RustPageLayer? IRustSurface.RustLayer => _layer;
    private RustUi? _rust;
    private CancellationTokenSource? _life;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    private int _heroVersion;
    private HomeWatchState? _homeWatch;
    private CancellationTokenSource? _homeLoad;
    private HomeLoadRequest? _homeRequest;
    // Looks twice a second whether Home rests, from its rows' showing until it has rested once.
    private readonly DispatcherTimer _rest = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private long _rowsShownAt;
    // The card under focus while the rows have it (Rust's Focus event), for the card menu; -1 when none.
    private int _focusRow = -1;
    private int _focusColumn = -1;

    public RustLandingPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, Host, () => OnLoaded(this, new RoutedEventArgs()));
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _rest.Tick += (_, _) => OnHomeRest();
        InitMenu();
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;


    internal bool IsHome => _feed == Feed.Home;

#if DEBUG_SERVER
    /// <summary>The debug server's home command is done (ShellPage.DebugHomeReady): Home shown and read.</summary>
    internal bool DebugHomeLoaded => IsHome && _rust is not null && !_home.IsLoading;
#endif

    /// <summary>Focus is in the page (not the shell's top bar).</summary>
    internal bool HasFocus => Host.FocusState != FocusState.Unfocused;

    private readonly RustPageFailure _failure;

    public void RestoreFocus()
    {
        if (!_failure.Focus()) Host.Focus(FocusState.Programmatic);
    }

    public bool OnBack()
    {
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        if (CloseMenu()) return true;
        if (LeaveWarning()) return true;
        // Back from the page is the shell's (BK-1: another landing goes Home, Home asks to leave).
        return false;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        var parameter = e.Parameter as string ?? LandingPages.HomeParameter;
        (_feed, _libraryId, _libraryScope, _libraryTitle) = e.Parameter is LibraryRecommendedEntry library
            ? (Feed.Library, library.LibraryId, library.MediaScope, library.Title)
            : (parameter == LandingPages.ForYouParameter ? Feed.ForYou : Feed.Home, null, null, null);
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
        var container = _container;
        _rust = RustPageFailure.Open(() => RustUi.OpenLanding(compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, OnLandingEvent));
        if (_rust is null)
        {
            _container?.Dispose();
            _container = null;
            _failure.Show();
            return;
        }
        _failure.Hide();
        _layer = RustPageLayer.Attach(Host, _container);
        Host.Title = _feed switch { Feed.Library => _libraryTitle ?? "Library", Feed.ForYou => "For You", _ => "Home" };
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        // As BrowsePage's entry focus: the page takes focus, which also closes the tab's dropdown it was chosen from.
        _rust.SetFocused(false);
        Host.Focus(FocusState.Programmatic);
        _life = new CancellationTokenSource();
        if (_feed == Feed.Home)
        {
            // HomeFeedState: what Home holds now, then a return's quiet read (OnShown), the events socket's reads, and
            // the first load if there was none.
            ShowHome(_rust);
            StartHomeLoad(_home.OnShown());
            StartHomeWatch();
            if (!_hasResult) StartHomeLoad(_home.BeginLoad());
            return;
        }
        if (_hasResult && _rows.Count > 0)
        {
            // Back from Detail: the rows kept, focus on the card left.
            ShowRows(_rust);
            ShowLibraryWarning(_libraryWarning);
            return;
        }
        _ = LoadAsync(quiet: false);
    }

    private void ShowHome(RustUi rust)
    {
        switch (_home.Status)
        {
            case HomeFeedStatus.Loading:
                rust.SetLandingState(RustUi.LandingState.Loading);
                break;
            case HomeFeedStatus.Error:
                ShowError(rust, _home.Error!);
                break;
            default:
                Apply(rust, _home.Rows, null);
                break;
        }
    }

    private void Close()
    {
        CloseMenu(restore: false);
        StopHomeWatch();
        _rest.Stop();
        _home.OnHidden();
        // HomeViewModel.onHidden drops a quiet read; the one filling an empty Home goes on, for the next showing.
        if (_homeRequest is { Quiet: true }) _homeLoad?.Cancel();
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _loading = false;
        _layer?.Detach();
        _layer = null;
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
            StartHomeLoad(quiet ? _home.RequestRefresh() : _home.BeginLoad());
            return;
        }
        if (_loading) return;
        _loading = true;
        if (!quiet && _rows.Count == 0) rust.SetLandingState(RustUi.LandingState.Loading);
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
            // TvLibraryDetailScreen.kt keeps a partly filled feed usable, with a bottom warning and Retry.
            if (_feed == Feed.Library) ShowLibraryWarning(_rows.Count > 0 ? error : null);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error(_feed == Feed.Library ? $"Rust landing: library {_libraryId} load" : "Rust landing: For You load", ex);
            if (token.IsCancellationRequested || !ReferenceEquals(rust, _rust)) return;
            // As BrowsePage did: a page with rows keeps them, a library's under its refill warning.
            var message = FailureText.For(ex, "Couldn't load this page.");
            if (_rows.Count == 0) ShowError(rust, message);
            else if (_feed == Feed.Library) ShowLibraryWarning(message);
        }
        finally
        {
            _loading = false;
        }
    }

    private void StartHomeLoad(HomeLoadRequest? request)
    {
        if (request is not null) _ = LoadHomeAsync(request);
    }

    /// <summary>
    /// BrowsePage.LoadHomeAsync: one HomeFeedState read and its states (the skeleton, the rows, empty with Refresh, the
    /// error). The state takes the result even while the page is away (a first load finishing under Detail); the
    /// page shows it when it is there. Then the read's retry, else the refresh that waited (ContinueHome).
    /// </summary>
    private async Task LoadHomeAsync(HomeLoadRequest request)
    {
        if (Session.Client is not { } client) return;
        var profileId = client.ProfileId;
        using var load = new CancellationTokenSource();
        _homeLoad = load;
        _homeRequest = request;
        if (_home.Status == HomeFeedStatus.Loading) _rust?.SetLandingState(RustUi.LandingState.Loading);
        bool Owns() => ReferenceEquals(client, Session.Client) && client.ProfileId == profileId;
        try
        {
#if DEBUG_SERVER
            var rows = DebugServer.TakeHomeEmptyOrThrow() ? Array.Empty<MediaRow>() :
                await client.Browse.LoadHomeAsync(LayoutV2.LandingArtwork, load.Token);
#else
            var rows = await client.Browse.LoadHomeAsync(LayoutV2.LandingArtwork, load.Token);
#endif
            if (!Owns() || !_home.Apply(request, rows)) return;
            if (_rust is { } rust) Apply(rust, _home.Rows, null);
            else
            {
                _hasResult = true;
                _rows = _home.Rows.Where(row => row.Cards.Count > 0).ToList();
            }
        }
        catch (OperationCanceledException) when (load.IsCancellationRequested)
        {
            // HomeViewModel.onHidden defers this quiet refresh until the next visible Home.
        }
        catch (Exception ex)
        {
            if (!Owns() || !_home.Fail(request, ex)) return;
            Log.Error("Rust landing: Home load", ex);
            if (_home.Status == HomeFeedStatus.Error && _rust is { } rust) ShowError(rust, _home.Error!);
        }
        finally
        {
            if (ReferenceEquals(_homeLoad, load))
            {
                _homeLoad = null;
                _homeRequest = null;
            }
            if (Owns() && _rust is not null) ContinueHome(client, profileId);
        }
    }

    /// <summary>After a read: its retry (HomeViewModel.kt refreshFromRealtime, 1b4732d90), else the refresh that waited.</summary>
    private void ContinueHome(SiloClient client, string? profileId)
    {
        if (_home.PendingRetry is { } retry) _ = RetryHomeAsync(retry, client, profileId);
        else StartHomeLoad(_home.TakePendingRefresh());
    }

    private async Task RetryHomeAsync(HomeRetry retry, SiloClient client, string? profileId)
    {
        Log.Info($"Rust landing: Home retry {retry.Retry} in {retry.Delay.TotalSeconds:0} s");
        await Task.Delay(retry.Delay);
        // A hidden Home, another read meanwhile, or another session or profile drops it (StartRetry answers null).
        if (_rust is not null && ReferenceEquals(client, Session.Client) && client.ProfileId == profileId)
            StartHomeLoad(_home.StartRetry(retry));
    }

    /// <summary>BrowsePage.StartHomeWatch: while Home is shown, the events socket's user_state signals re-read it quietly.</summary>
    private void StartHomeWatch()
    {
        if (_homeWatch is not null || !_home.IsShown || Session.Client is not { ProfileId: { Length: > 0 } profileId } client) return;
        HomeWatchState? watch = null;
        try
        {
            watch = new HomeWatchState(client, profileId,
                () => _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () => OnHomeWatchRefresh(watch!, client, profileId)),
                note => Log.Info("Rust landing: Home events: " + note));
            _homeWatch = watch;
            watch.Start();
        }
        catch (Exception error)
        {
            // Home keeps its own reads without the socket.
            Log.Error("Rust landing: Home events", error);
            watch?.Dispose();
            _homeWatch = null;
        }
    }

    private void OnHomeWatchRefresh(HomeWatchState watch, SiloClient client, string profileId)
    {
        try
        {
            if (!ReferenceEquals(_homeWatch, watch)) return;
            if (_rust is null || !ReferenceEquals(client, Session.Client) || client.ProfileId != profileId)
            {
                StopHomeWatch();
                return;
            }
            StartHomeLoad(_home.RequestRefresh());
        }
        catch (Exception error)
        {
            Log.Error("Rust landing: Home events refresh", error);
        }
    }

    private void StopHomeWatch()
    {
        _homeWatch?.Dispose();
        _homeWatch = null;
    }

    private void Apply(RustUi rust, IReadOnlyList<MediaRow> rows, string? error)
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
        rust.SetLandingState(RustUi.LandingState.Empty, title, message, button);
        Host.Clear();
    }

    private void ShowError(RustUi rust, string message)
    {
        _remembered = null;
        rust.SetLandingState(RustUi.LandingState.Error, message, null, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    /// <summary>The rows to Rust, each on its remembered card and focus on the remembered one (else the first).</summary>
    private void ShowRows(RustUi rust)
    {
        var prefs = MenuCardOverlays.Current;
        var raster = XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        CardOverlayMetrics? metrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Poster.Width, false,
            LayoutV2.Tokens.Poster.Width, raster);
        // Wide cards measure their own badges (CardOverlayMetrics), as Continue Watching shows them.
        CardOverlayMetrics? wideMetrics = prefs is null ? null : CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, LayoutV2.Tokens.Wide.Width, true,
            LayoutV2.Tokens.Poster.Width, raster);
        var rows = _rows.Select(row => RustLandingItems.Row(row, card => card.IsCollection ? Array.Empty<RustGridBadge>()
            : Badges(card, prefs, row.Shape == CardShape.Poster ? metrics : wideMetrics))).ToList();
        _pictures.Clear();
        var focus = RustLandingItems.Focus(_rows, _remembered);
        // SetRows settles the hero and posts picture requests immediately. Restore the rails as data,
        // without driving focus through the first card and every remembered row on the way.
        for (var i = 0; i < _rows.Count; i++)
        {
            if (_rowFocus.TryGetValue(_rows[i].Id, out var saved))
                rows[i] = rows[i] with { Column = ColumnOf(_rows[i], saved.Key), Slot = saved.Slot };
        }
        rust.SetRows(RustLandingItems.Json(rows, metrics, prefs?.Preset ?? CardOverlayPreset.Classic, wideMetrics,
            url => RustUi.PictureKey(_pictures, url)),
            focus?.Row ?? 0, focus?.Column ?? rows[0].Column);
        rust.SetLandingState(RustUi.LandingState.Content);
        Host.SetItems(Array.Empty<string>(), append: false);
        if (IsHome && !Rav1gPrewarm.Requested)
        {
            _rowsShownAt = Environment.TickCount64;
            _rest.Start();
        }
    }

    /// <summary>Once Home rests, AV1's GPU programs are built ahead of the title that will need them.</summary>
    private void OnHomeRest()
    {
        if (Environment.TickCount64 - Math.Max(_rowsShownAt, UiCollection.LastInput) < HomeRestMs) return;
        _rest.Stop();
        Rav1gPrewarm.ForHome(_rows);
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
            var (fill, ink, edge) = CardOverlayColors.ColorsFor(prefs, badge);
            return new RustGridBadge(badge.Position, RustGridItems.BadgeText(badge, prefs.Preset, uppercase),
                RustGridItems.Argb(fill), RustGridItems.Argb(ink), RustGridItems.Argb(edge));
        }).ToList();
    }

    private MediaCard? CardAt(int row, int column) =>
        row >= 0 && row < _rows.Count && column >= 0 && column < _rows[row].Cards.Count ? _rows[row].Cards[column] : null;

    private void OnLandingEvent(RustUi.LandingEventKind kind, int first, int second, string text)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        switch (kind)
        {
            case RustUi.LandingEventKind.Activate:
                Open(first, second, text);
                break;
            case RustUi.LandingEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                {
                    if (_pictures.TryGetValue(key, out var uri)) _ = DeliverPictureAsync(rust, key, uri, life.Token);
                    else rust.LandingPicture(key, null);
                }
                break;
            case RustUi.LandingEventKind.Focus:
                (_focusRow, _focusColumn) = first >= 0 ? (first, second) : (-1, -1);
                if (first >= 0 && RustLandingItems.Target(_rows, first, second) is { } target)
                {
                    _remembered = target;
                    _rowFocus[target.SectionId] = (target.ItemId, rust.ReturnSlot);
                }
                Host.FocusChanged(first < 0 ? -1 : 0, text);
                break;
            case RustUi.LandingEventKind.Hero:
                if (CardAt(first, second) is { ContentId: var id } card && id == text) _ = EnrichAsync(rust, first, second, card, life.Token);
                break;
            case RustUi.LandingEventKind.Button:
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
        shell.OpenDetail(card.ContentId);
    }

    /// <summary>
    /// BrowsePage.ShowDetailLineAsync and PrefetchAround: the title's ratings and credit (an episode's from its series)
    /// once its detail has loaded, and the neighbours' details warmed for the next rests and the page a press opens.
    /// </summary>
    private async Task EnrichAsync(RustUi rust, int row, int column, MediaCard card, CancellationToken token)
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
            // Keep what the card showed when its detail is unavailable, as BrowsePage did.
        }
    }

    // Artwork's disk cache, as the XAML cards use it; Rust decodes the file at the size it draws.
    private async Task DeliverPictureAsync(RustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        var cached = false;
        try
        {
            path = await Artwork.CachedFileAsync(uri, out cached);
        }
        catch (Exception ex)
        {
            Log.Error("Rust landing artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.LandingPicture(key, path, cached);
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        _leaving = false;
        if (MenuKey(e) || WarningKey(e)) return;
        // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                // TB-2: Up from the first row (or a state's button) enters the selected tab, whose dropdown opens as
                // from BrowsePage.
                ShellPage.Current?.FocusSelectedTab();
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack → ShellPage.OnBack → BK-1).
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (MenuKeyUp(e)) return;
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
