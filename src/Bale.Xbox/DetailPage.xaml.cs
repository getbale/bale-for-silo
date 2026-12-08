using System.Numerics;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Microsoft.Kiota.Abstractions;
using Windows.System;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>A title's detail page (TvItemDetailScreen). Opened with the content id as the navigation parameter.</summary>
public sealed partial class DetailPage : Page, IBackHandler, IRestoresFocus, IPlaybackMenuTree
{
#if DEBUG_SERVER
    internal string DebugRoute => $"content={_contentId}";
#endif

    private ItemDetail? _routedEpisode;
    private PlaybackSummaryValues _compactPlayback = PlaybackSummaryValues.Empty;

    private CompactHeroLayer? SharedHero(bool create = false) => (Frame as PageFrame)?.GetDetailHero(this, create);

    private static bool UsesSeriesLayout(ItemDetail detail) => detail.PlaysEpisodes;

    private readonly Rail _seasonsRail;
    private readonly RailView _episodesRail;
    private readonly RailView _castRail;
    private readonly CardMenuHost _cardMenu;
    private string _contentId = string.Empty;
    private ItemDetail? _detail;
    private EpisodeCard? _playEpisode;
    private readonly PlaybackSummaryState _playbackSummary = new();
    private string? _nextUpPlaybackTargetId;
    private ItemDetail? _nextUpPlaybackDetail;
    private bool _nextUpPlaybackLoading;
    private int _playbackLoadVersion;
    private SeriesDetailEntry? _routeEntry;
    private Control? _lastFocused;
    private int _episodeLoadVersion;
    private List<SeasonView> _tabs = new();
    private SeasonView? _selectedTab;
    // TvItemDetailScreen.kt's isShowingSeriesOverview: a series page's hero shows the series until an
    // entry season/episode, a season pick or episode focus; More > Show Series Info returns to it.
    private bool _seriesOverview = true;
    // TvItemDetailViewModel.kt's loadedSeason: belongs to the mounted rail, not the pending tab.
    private long? _shownSeason;
    private bool _seasonsLoading;
    private bool _episodesLoading;
    private bool _busy;

    public DetailPage()
    {
#if DEBUG_SERVER
        var debugStarted = DebugDetailOpenTiming.Shared.Now();
#endif
        _pageCancellation = _pageWork.Token;
        InitializeComponent();
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.Span("init", debugStarted);
#endif
        PlaybackMenus.Register(this);
        _cardMenu = new CardMenuHost(this, PageScroller, item =>
        {
            if (item is EpisodeView episode) _ = PlayEpisodeAsync(episode);
            else if (IsCollectionsItem(item)) OpenCollectionsItem(item);
            else OpenSimilar(item);
        });
        _cardMenu.Changed += OnMenuCardChanged;
        Loaded += OnDetailLoaded;
        Unloaded += OnDetailUnloaded;

        // Show / Season tabs reveal the focused tab without pinning; entering lands on the selected one.
        _seasonsRail = Rail.Attach(Seasons);
        _seasonsRail.Pin = false;
        _seasonsRail.Center = true;
        _seasonsRail.EntryItem = () => _selectedTab;
        _seasonsRail.Entered += () => ScrollTo(0);
        _seasonDwellTimer.Tick += OnSeasonDwell;

        // The section joins the page only once it has a row (PlaceCollectionsSection).
        SupportingSections.Children.Remove(CollectionsSection);
#if DEBUG_SERVER
        var debugV2 = DebugDetailOpenTiming.Shared.Now();
#endif
        ConfigureLayoutV2();
        _seasonsRail.Center = false;
        Seasons.Loaded += OnV2SeasonsLoaded;
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.Span("v2setup", debugV2);
#endif

        _episodesRail = AttachDetailRail(EpisodeShelf, FocusMap.Episodes, LayoutV2.Wide,
            item => { if (item is EpisodeView episode) _ = PlayEpisodeAsync(episode); }, () => ScrollTo(0));
        _episodesRail.ItemFocused += (_, item) => OnEpisodeFocused(item as EpisodeView);
        _episodesRail.ReleaseUnboundCard = item => (item as EpisodeView)?.ReleaseStill();
        _episodesRail.EdgeReached += RetryEpisodeNeighbour;
        _castRail = AttachDetailRail(CastSection, CastZone, LayoutV2.Cast, item => _ = OpenCastAsync(item));
        _trailersRail = AttachDetailRail(TrailersSection, TrailersZone, LayoutV2.Wide,
            item => { if (item is TrailerView view) _ = PlayTrailerAsync(view.Card, view); });
        _similarRail = AttachDetailRail(SimilarSection, SimilarZone, LayoutV2.Poster, OpenSimilar);
        _collectionsRail = AttachDetailRail(CollectionsSection, CollectionsZone, LayoutV2.Poster, OpenCollectionsItem);

        SynopsisReader.Dismissed += RestoreSynopsisFocus;
        SelectorMenu.Chosen += OnPlaybackOptionChosen;
        SelectorMenu.Dismissed += DismissSelectorMenu;

        // Row entry lands on the remembered hero action, else Play (Apple 067e6cee). Menu dismiss and player
        // return supply an explicit entry target without fighting Rail's focus boundary.
        _actionsRail = Rail.Attach(Actions);
        _actionsRail.Pin = false;
        _actionsRail.EntryItem = () => _actionEntryTarget ?? HeroEntry();
        Actions.GotFocus += (_, args) =>
        {
            if (HeroActionOf(args.OriginalSource) is { } action) _heroAction = action;
            ScrollTo(0);
            if (_detail is { } detail && ShowingSeriesOverview)
            {
                ShowEditorial(detail, null);
            }
        };

        PageContent.GotFocus += (_, args) => _lastFocused = args.OriginalSource as Control ?? _lastFocused;

        // The page moves only by the anchors above, never by a focused element's own bring-into-view.
        PageContent.BringIntoViewRequested += (_, args) => args.Handled = true;
        PageScroller.PreviewKeyDown += OnPagePreviewKeyDown;
        MorePopover.ActionSelected += OnMoreActionSelected;
        MorePopover.Dismissed += () => HideMorePopover(restoreFocus: true);
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.Span("ctor", debugStarted);
#endif
    }

    /// <summary>
    /// Keyboard Up/Down move focus like the d-pad. The page and season ScrollViewers would otherwise
    /// take the arrows to scroll, so focus lagged behind or stuck. Gamepad keys already go to the focus engine.
    /// </summary>
    private void OnPagePreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        try
        {
            var right = e.Key is VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight;
            var left = e.Key is VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft;
            if (right || left)
            {
                // Any deliberate direction revokes a pending exact-card restore (TvSimilarFocusRestoration.kt).
                _focusGeneration++;
                // The shared Rail owns horizontal action/season boundaries; never leave the row.
            }

            var direction = VerticalDirection(e.Key);
            if (direction == FocusNavigationDirection.None)
            {
                return;
            }

            // Logical section steps never let geometric search fall sideways at a rail/grid edge.
            MoveSectionFocus(e.OriginalSource as DependencyObject, direction);

            // Handled even when nothing lies that way: a vertical key never scrolls or moves focus sideways.
            e.Handled = true;
        }
        catch (Exception ex)
        {
            Log.Error("Detail keys", ex);
        }
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.At("navigatedTo");
#endif
        _active = true;
        // The TV may have changed since launch: refresh before any selector or readout picks a version.
        PlaybackClaims.RefreshVersionMatch();
        if (Session.Client is { } client) _ = LoadAutomaticAudioPolicyAsync(client);
        if (e.Parameter is DetailReturnEntry saved)
        {
            RestoreEntry(saved);
            return;
        }

        // TVDetailActions.swift resets its memory to Play for each page (focusResetKey); a return keeps it.
        _heroAction = null;
        _routeEntry = e.Parameter as SeriesDetailEntry;
        _openedFromRelated = e.Parameter is RelatedDetailEntry;
        _loadingType = e.Parameter switch
        {
            LandingDetailEntry landing => landing.Type,
            RelatedDetailEntry related => related.Type,
            DetailLoadingEntry detail => detail.Type,
            _ => null,
        };
        _contentId = _routeEntry?.SeriesId ?? (e.Parameter as RelatedDetailEntry)?.ContentId
            ?? (e.Parameter as LandingDetailEntry)?.ContentId ?? (e.Parameter as DetailLoadingEntry)?.ContentId ?? e.Parameter as string ?? string.Empty;
        Log.Info("Detail: navigated to " + _contentId);
        await LoadAsync();
    }

    private void PopulateLoadingDetail(Canvas tiles)
    {
        LoadingSkeleton.Info(tiles, actions: true);
        var tokens = LayoutV2.Tokens;
        if (_routeEntry is not null || _loadingType is "series" or "episode")
            LoadingSkeleton.Row(tiles, LayoutV2.Wide,
                tokens.FirstRowLine + tokens.TabHeight + tokens.GapMedium, tokens.CardRadius);
        else if (_loadingType is "movie") LoadingSkeleton.Cast(tiles);
    }

    private string? _loadingType;

    private async Task LoadAsync()
    {
        if (Session.Client is not { } client)
        {
            return;
        }

        LoadingSkeleton.Show(LoadingTiles, true, PopulateLoadingDetail);
#if DEBUG_SERVER
        _debugLoadState = "loading";
        DebugDetailOpenTiming.Shared.At("loadStart");
#endif
        ErrorPanel.Visibility = Visibility.Collapsed;
        PageScroller.Visibility = Visibility.Visible;
        _playEpisode = null;
        _nextUpPlaybackTargetId = null;
        _nextUpPlaybackDetail = null;
        _nextUpPlaybackLoading = false;
        _playbackLoadVersion++;
        _shownSeason = null;
        _routedEpisode = null;
        _episodeLoadVersion++;
        try
        {
            // Preloaded from Home when the card had focus, so this is usually instant.
            // Cancel this page's wait, not the shared data-only prefetch in DetailFeed.
#if DEBUG_SERVER
            var read = client.Detail.GetAsync(_contentId);
            DebugDetailOpenTiming.Shared.MarkDataStart(preloaded: read.IsCompleted);
            var detail = await read.WaitAsync(_pageCancellation);
            DebugDetailOpenTiming.Shared.MarkDataReady();
#else
            var detail = await client.Detail.GetAsync(_contentId).WaitAsync(_pageCancellation);
#endif
            if (!_active) return;
            var entry = _routeEntry;
            if (detail.SeriesEntry is { } redirect)
            {
                try
                {
                    // TvItemDetailScreen.kt replaces episode/season routes in place. Never push a
                    // second detail entry: Back must return to the card, not redirect in a loop.
                    var parent = await client.Detail.GetAsync(redirect.SeriesId).WaitAsync(_pageCancellation);
                    if (!_active) return;
                    if (parent.IsSeries)
                    {
                        if (detail.Type == "episode") _routedEpisode = detail;
                        detail = parent;
                        entry = redirect;
                    }
                }
                catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { return; }
                catch (Exception ex)
                {
                    // Like tvSeriesDetailRedirect's defensive parent check, retain a usable leaf.
                    Log.Error("Detail series redirect", ex);
                }
            }

            _detail = detail;
#if DEBUG_SERVER
            var debugStep = DebugDetailOpenTiming.Shared.Now();
            ShowHero(detail);
            DebugDetailOpenTiming.Shared.Span("showHero", debugStep);
            debugStep = DebugDetailOpenTiming.Shared.Now();
            ShowCast(detail);
            DebugWatchDetailOpen();
            ShowSupportingSections(detail);
            DebugDetailOpenTiming.Shared.Span("sections", debugStep);
#else
            ShowHero(detail);
            ShowCast(detail);
            ShowSupportingSections(detail);
#endif
            // TvItemDetailViewModel loads recommendations after publishing the hero, never in its critical path.
            LoadingSkeleton.Show(LoadingTiles, false, PopulateLoadingDetail);
            _ = LoadSimilarAsync(detail);
            // A new load shows no collections row until its own read answers (TvItemDetailViewModel.loadDetail).
            ShowCollections(null);
            _ = LoadCollectionsAsync(detail);
            FocusRetry.Until(PlayButton, () => !_active || PlayButton.Focus(FocusState.Programmatic));

            if (detail.PlaysEpisodes)
            {
                await LoadSeasonsAsync(client.Detail, detail, entry);
            }
#if DEBUG_SERVER
            _debugLoadState = "loaded";
#endif
        }
        catch (Exception) when (_pageCancellation.IsCancellationRequested) { }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
#if DEBUG_SERVER
            _debugLoadState = "not-found";
#endif
            ShowError("This title isn't available anymore.");
        }
        catch (Exception ex)
        {
#if DEBUG_SERVER
            _debugLoadState = "failed";
#endif
            Log.Error($"Detail {_contentId} load", ex);
            ShowError($"Couldn't load this title. {ex.Message}");
        }
        finally
        {
            LoadingSkeleton.Show(LoadingTiles, false, PopulateLoadingDetail);
        }
    }

    private void ShowHero(ItemDetail detail)
    {
        PublishCompactHero(detail);
        ShowPlayback();
        ShowFlags(detail.Flags);
    }

    internal void OnCompactHeroReady()
    {
        if (ErrorPanel.Visibility == Visibility.Visible) (Frame as PageFrame)?.ClearDetailHero(this);
        else if (_detail is { } detail) PublishCompactHero(detail);
    }

    private void PublishCompactHero(ItemDetail detail)
    {
        // OnNavigatedTo may already have data before PageFrame installs its incoming slot.
        if (!IsLoaded || SharedHero(create: true) is not { } hero) return;
        AttachSynopsis(hero.EditorialBlock, hero);
        var episode = ShowingSeriesOverview ? null : _playEpisode;
        var routedEpisode = episode is null ? _routedEpisode : null;
        var editorial = WithEditorialRatings(detail, episode, routedEpisode);
        UpdateSynopsisReader(editorial, episode, routedEpisode);
        hero.ShowDetail(editorial, episode, routedEpisode,
            keepLandingArt: (Frame as PageFrame)?.KeepsLandingArt(this) == true);
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.MarkHero();
#endif
        RefreshSynopsisFocus();
        hero.ShowPlayback(_compactPlayback);
        UpdateCompactHeroScroll();
    }

    private void UpdateCompactHeroScroll()
    {
        if (!_active) return;
        SharedHero()?.SetScrollOffset(PageScroller.VerticalOffset);
        ActionStatus.Opacity = PageScroller.VerticalOffset == 0 ? 1 : 0;
    }

    /// <summary>
    /// The facts line and synopsis for the title or focused episode.
    /// </summary>
    private void ShowEditorial(ItemDetail detail, EpisodeCard? episode)
    {
        var routedEpisode = episode is null ? _routedEpisode : null;
        var editorial = WithEditorialRatings(detail, episode, routedEpisode);
        UpdateSynopsisReader(editorial, episode, routedEpisode);
        SharedHero()?.ShowEditorial(editorial, episode, routedEpisode);
        RefreshSynopsisFocus();
    }

    private ItemDetail WithEditorialRatings(ItemDetail detail, EpisodeCard? episode, ItemDetail? routedEpisode)
    {
        if (routedEpisode is not null) return detail with { Ratings = routedEpisode.Ratings };
        if (episode is null) return detail;
        var loaded = _nextUpPlaybackDetail;
        return detail with { Ratings = loaded is not null && loaded.ContentId == episode.ContentId ? loaded.Ratings : [] };
    }

    private string? PlayTargetId => _detail is { } detail
        ? detail.PlaysEpisodes ? _playEpisode?.ContentId : detail.PlayTargetId
        : null;

    private void ShowPlayback()
    {
        if (_detail is not { } detail)
        {
            return;
        }

        ShowV2Play(detail);
        StartOverButton.Visibility = Core.Detail.PlayLabel.ResumeFor(detail, _playEpisode) is > 0 ? Visibility.Visible : Visibility.Collapsed;
        var targetId = detail.PlaysEpisodes ? _playEpisode?.ContentId : null;
        if (_nextUpPlaybackTargetId != targetId)
        {
            _nextUpPlaybackTargetId = targetId;
            _nextUpPlaybackDetail = null;
            _nextUpPlaybackLoading = targetId is not null && Session.Client is not null;
            var version = ++_playbackLoadVersion;
            if (targetId is not null && Session.Client is { } client)
            {
                // The episode rail has no tracks. Fetch the same focused target that Play uses,
                // reusing DetailFeed's cache when focus returns (TvItemDetailViewModel.kt).
                _ = LoadNextUpPlaybackDetailAsync(client.Detail, detail.ContentId, targetId, version);
            }
        }

        ShowPlaybackSummary();
    }

    private async Task LoadNextUpPlaybackDetailAsync(DetailFeed feed, string ownerId, string targetId, int version)
    {
        ItemDetail? playbackDetail = null;
        try
        {
            playbackDetail = await feed.GetAsync(targetId).WaitAsync(_pageCancellation);
        }
        catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            Log.Error("Detail playback summary", ex);
        }

        // A -> B -> A can finish out of order, including after leaving this detail page.
        if (!_active || version != _playbackLoadVersion || _detail?.ContentId != ownerId || _playEpisode?.ContentId != targetId)
        {
            return;
        }

        _nextUpPlaybackDetail = playbackDetail;
        _nextUpPlaybackLoading = false;
        if (playbackDetail is not null && !ShowingSeriesOverview && _detail is { } detail)
            ShowEditorial(detail, _playEpisode);
        ShowPlaybackSummary();
    }

    private void ShowPlaybackSummary()
    {
        if (_detail is not { } detail) return;
        var playbackDetail = PlaybackDetail;
        var selection = _playbackSelections.For(playbackDetail);
        var version = playbackDetail is null ? null : PlaybackFormatting.SelectDisplayVersion(playbackDetail, selection);
        // A first rav1g open compiles its pipelines (~6.5 s on a Series X): a version that will play on rav1g starts them
        // while the viewer reads this page, once per process and off the UI thread (owner, 2026-11-26; Rav1gPrewarm).
        if (_active) Rav1gPrewarm.ForDetail(version);
        // TvItemDetailScreen.kt / TvPlaybackSelectorRow.kt share this ordinal and known-state between
        // the Audio value and subtitle Auto context. A series/season resolves only its Play episode.
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, _preferredAudioLanguage,
            _audioSelectionCapabilities, _playbackSelections.PendingAudioChoiceFor(playbackDetail));
        var values = _playbackSummary.Update(detail, _playEpisode?.ContentId, _nextUpPlaybackDetail,
            _nextUpPlaybackLoading || _episodesLoading || _seasonsLoading,
            selection.FileId, selection.AudioIndex, selection.SubtitleIndex,
            automaticAudioResolutionKnown: _audioSelectionCapabilities is not null,
            automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: _subtitleAutoContext,
            selectedEditionId: selection.EditionId);
        _compactPlayback = values;
        SharedHero()?.ShowPlayback(values);
    }

    private void ShowFlags(ItemFlags flags)
    {
        if (_v2WatchlistAdd is { } add && _v2WatchlistAdded is { } added)
        {
            add.Visibility = flags.InWatchlist ? Visibility.Collapsed : Visibility.Visible;
            added.Visibility = flags.InWatchlist ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    private async Task LoadSeasonsAsync(DetailFeed feed, ItemDetail detail, SeriesDetailEntry? entry, bool? seriesOverview = null)
    {
        // TvItemDetailScreen.kt keeps the series viewport mounted even when the season request
        // fails. Only the title request owns the full-page error panel. The route's entry (a
        // season or an episode) takes the hero once; otherwise a series opens on its overview.
        _seriesOverview = seriesOverview ?? entry is null;
        var openingFocusGeneration = _focusGeneration;
        _tabs = [];
        Seasons.ItemsSource = _tabs;
        EpisodesSection.Visibility = Visibility.Visible;
        _seasonsLoading = true;
        SetEpisodesLoading(false);
        var seriesId = detail.IsSeries ? detail.ContentId : detail.SeriesId;
        try
        {
            if (seriesId is not null)
            {
                var seasonRead = feed.SeasonsAsync(seriesId, _pageCancellation);
                if (Session.Client?.Settings is { } settings)
                {
                    var titleArt = settings.RefreshTitleArtAsync();
                    var episodeImages = settings.RefreshEpisodeImagesAsync();
                    await Task.WhenAll(seasonRead, titleArt, episodeImages).WaitAsync(_pageCancellation);
                    _episodeTitleArt = await titleArt;
                    _episodeImages = await episodeImages;
                }
                var seasons = await seasonRead;
                if (!_active) return;
                _tabs.AddRange(seasons.Select(season => new SeasonView(season)));
            }
        }
        catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            Log.Error("Detail seasons", ex);
        }

        _seasonsLoading = false;
        if (!_active) return;
        Seasons.ItemsSource = _tabs.ToList();
        var entrySeason = entry?.SeasonNumber ?? detail.SeasonNumber;
        var selected = _tabs.FirstOrDefault(tab => tab.Season?.Number == entrySeason) ?? PlaySeasonTab();
        if (selected is not null)
        {
            var focusEntry = entry?.EpisodeId is not null;
            focusEntry &= openingFocusGeneration == _focusGeneration;
            await SelectTabAsync(selected, preferredEpisodeId: entry?.EpisodeId, focusEntry: focusEntry);
        }
        else
        {
            SetEpisodesLoading(false);
        }
    }

    /// <summary>
    /// The initial next-up season; Show subsequently keeps the current season (TvItemDetailScreen.kt).
    /// Specials are listed first but don't open a series on their own (CatalogModels.kt).
    /// </summary>
    private SeasonView? PlaySeasonTab() =>
        _tabs.FirstOrDefault(tab => tab.Season is { IsSpecials: false } season && season.Number == _detail?.PlaySeasonNumber)
        ?? _tabs.FirstOrDefault(tab => tab.Season is { IsSpecials: false })
        ?? _tabs.FirstOrDefault();

    /// <summary>A series page whose hero shows the series itself, not an episode.</summary>
    private bool ShowingSeriesOverview => _seriesOverview && _detail?.IsSeries == true;

    private void SetEpisodesLoading(bool loading)
    {
        _episodesLoading = loading;
        // TvItemDetailScreen.kt waits for both requests. Focusing Show while seasons are still
        // loading must not replace the empty rail's skeleton with the final empty message.
        var pending = loading || _seasonsLoading;
        var empty = _episodeCount == 0;
        EpisodeShelf.CardsVisibility = empty ? Visibility.Collapsed : Visibility.Visible;
        EpisodesLoading.Visibility = pending && empty ? Visibility.Visible : Visibility.Collapsed;
        NoEpisodes.Visibility = !pending && empty ? Visibility.Visible : Visibility.Collapsed;
        ShowPlaybackSummary();
    }

    private void OnEpisodesLoadingSizeChanged(object sender, SizeChangedEventArgs e)
    {
        // TvSeriesEpisodeRailSkeleton clips to its footprint, without changing the real rail's
        // shared focus envelope. Use the host's actual width so the fifth card clips on resize.
        if (sender is FrameworkElement skeleton)
        {
            skeleton.Clip = new RectangleGeometry { Rect = new Windows.Foundation.Rect(0, 0, e.NewSize.Width, e.NewSize.Height) };
        }
    }

    private void SetPlayEpisode(EpisodeCard? episode)
    {
        _playEpisode = episode;
        foreach (var view in EpisodeViews)
            view.SetCurrent(view.Episode.ContentId == episode?.ContentId);

        ShowPlayback();
    }

    private void UpdateTabs()
    {
        if (Seasons.ItemsPanelRoot is null)
        {
            Seasons.UpdateLayout();
        }

        // Under AOT the containers don't come back as ContentPresenter; go by each tab's DataContext.
        foreach (var container in (IEnumerable<UIElement>?)Seasons.ItemsPanelRoot?.Children ?? Array.Empty<UIElement>())
        {
            if (FindChild<ToggleButton>(container) is { DataContext: SeasonView view } tab)
            {
                ApplySeasonTab(tab, view);
            }
        }
    }

    /// <summary>A tab realized after the selection changed is styled here, as UpdateTabs styles the realized ones.</summary>
    private void OnTabLoaded(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleButton { DataContext: SeasonView view } tab)
        {
            ApplySeasonTab(tab, view);
        }
    }

    /// <summary>Sets the realized season tab's label and selection.</summary>
    private void ApplySeasonTab(ToggleButton tab, SeasonView view)
    {
        tab.IsChecked = ReferenceEquals(view, _selectedTab);
        ApplyV2SeasonTab(tab, view);
    }

    private void ShowCast(ItemDetail detail)
    {
        CastSection.Visibility = detail.ShowsSupportingSections && detail.Cast.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        // TvCastCrewSection.kt caps the rail at 24 people, preserving the server's cast order.
        CastSection.ItemsSource = detail.Cast.Take(24).Select(member => new CastView(member, _artworkOwner, CastSection.CardWidth, true)).ToList();
        CastSection.SetLayoutV2ItemCount(_castRail.Count);
    }

    private static bool IsWithin(DependencyObject? element, DependencyObject ancestor)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (ReferenceEquals(node, ancestor))
            {
                return true;
            }
        }

        return false;
    }

    private void ScrollTo(double offset) => PageScroller.ChangeView(null, Math.Max(0, offset), null);

    /// <summary>
    /// Rest the body section's heading on the first-row line (PM-Detail-Scroll). Lateral steps belong to Rail.
    /// </summary>
    private void AnchorSection(FrameworkElement section)
    {
        var tokens = LayoutV2.Tokens;
        var top = section.TransformToVisual(PageContent).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
        ScrollTo(DetailFocusScroll.Target(top, section.ActualHeight, tokens.FirstRowLine, tokens.SafeTop,
            tokens.SafeBottom, PageScroller.ScrollableHeight));
    }

    private void ApplyCardFocus(ContentControl? item, bool focused)
    {
        if (!focused && item is not null && CardFocus.IsRetained(item)) return;
        if (item?.ContentTemplateRoot is not FrameworkElement root)
        {
            return;
        }

        if (item.Content is TrailerView) CardCaptionScroll.FocusChanged(item, root, focused);
        if (item.Content is TrailerView) ApplyTrailerFocus(root, focused);
        else CardFocus.ApplyRingOnly(item, focused);
        if (root.FindName("ExploreAll") is Control surface)
            VisualStateManager.GoToState(surface, focused ? "Focused" : "Resting", false);
    }

    private async void OnPlayClick(object sender, RoutedEventArgs e)
    {
        // TvItemDetailScreen.kt never plays an empty series container while its target loads.
        if (PlayTargetId is { } target) await OpenPlayerAsync(target, null, fromEpisode: false);
    }

    private async void OnStartOverClick(object sender, RoutedEventArgs e)
    {
        if (PlayTargetId is { } target) await OpenPlayerAsync(target, 0.0, fromEpisode: false);
    }

    /// <summary>
    /// TvDetailEpisodeRail.kt's onEpisodeSelected and tvOS quickPlayEpisode: the episode plays from its own saved position
    /// (startFromBeginning false), with the series page's return focus on its card. Keyboard and gamepad A reach this
    /// through CardMenuHost, and RailView invokes the same action for a pointer tap.
    /// </summary>
    private Task PlayEpisodeAsync(EpisodeView view) => OpenPlayerAsync(view.Episode.ContentId, null, fromEpisode: true);

    private void OnMenuCardChanged(object item)
    {
        if (item is EpisodeView view)
        {
            if (_playEpisode?.ContentId == view.Episode.ContentId) SetPlayEpisode(view.Episode);
            // Container aggregate flags are re-read on the next visit, without reloading or replacing this rail.
            if (_detail is { } detail) Session.Client?.Detail.Forget(detail.ContentId);
        }
        else if (item is CardView card)
        {
            _similarCards = _similarCards.Select(existing => existing.ContentId == card.Card.ContentId ? card.Card : existing).ToList();
        }
    }

    private static FocusNavigationDirection VerticalDirection(VirtualKey key) => key switch
    {
        VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => FocusNavigationDirection.Up,
        VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => FocusNavigationDirection.Down,
        _ => FocusNavigationDirection.None,
    };

    private void OnMoreClick(object sender, RoutedEventArgs e) => ShowMoreMenu();

    private void ShowMoreMenu(Controls.DetailMoreAction? preferred = null)
    {
        if (_detail is not { } detail || MorePopover.IsOpen || SelectorMenu.IsOpen)
        {
            return;
        }

        var season = _selectedTab?.Season;
        var showSeasonWatched = detail.IsSeries && !ShowingSeriesOverview && season is { EpisodeCount: > 0, ContentId.Length: > 0 };
        var showSeriesInfo = detail.IsSeries && !ShowingSeriesOverview;
        var hasSeries = detail.Type is "episode" or "season" && !string.IsNullOrWhiteSpace(detail.SeriesId);
        var showGoToSeason = hasSeries && detail.Type == "episode" && detail.SeasonNumber is > 0;
        var state = new Controls.DetailMoreState(
            ShowSeriesInfo: showSeriesInfo,
            IsFavorite: detail.Flags.IsFavorite,
            WatchedLabel: DetailActions.WatchedLabel(detail.Type, detail.Flags.Played),
            ShowSeasonWatched: showSeasonWatched,
            SeasonWatchedLabel: season is null ? string.Empty : $"Mark {season.Title} {(season.Played ? "Unwatched" : "Watched")}",
            ShowGoToSeason: showGoToSeason,
            GoToSeasonLabel: $"Go to Season {detail.SeasonNumber}",
            ShowGoToSeries: hasSeries);
        _lastFocused = MoreButton;
        PageScroller.IsEnabled = false;
        MorePopover.ShowV2(state, MoreButton, V2PlaybackActions(), preferred);
    }

    private void OnMoreActionSelected(Controls.DetailMoreAction action)
    {
        HideMorePopover(restoreFocus: action is not (Controls.DetailMoreAction.GoToSeason or Controls.DetailMoreAction.GoToSeries
            or Controls.DetailMoreAction.Quality or Controls.DetailMoreAction.Audio
            or Controls.DetailMoreAction.Subtitles or Controls.DetailMoreAction.Edition));
        switch (action)
        {
            case Controls.DetailMoreAction.Quality:
                OpenSelectorMenu(PlaybackSelectorKind.Version, MoreButton, "Quality", action);
                break;
            case Controls.DetailMoreAction.Audio:
                OpenSelectorMenu(PlaybackSelectorKind.Audio, MoreButton, "Audio", action);
                break;
            case Controls.DetailMoreAction.Subtitles:
                OpenSelectorMenu(PlaybackSelectorKind.Subtitles, MoreButton, "Subtitles", action);
                break;
            case Controls.DetailMoreAction.Edition:
                OpenSelectorMenu(PlaybackSelectorKind.Edition, MoreButton, "Edition", action);
                break;
            case Controls.DetailMoreAction.ShowSeriesInfo:
                _ = ShowSeriesInfoAsync();
                break;
            case Controls.DetailMoreAction.ToggleFavorite:
                _ = ToggleAsync(flags => flags with { IsFavorite = !flags.IsFavorite }, (feed, id, flags) => feed.SetFavoriteAsync(id, flags.IsFavorite));
                break;
            case Controls.DetailMoreAction.ToggleWatched:
                _ = ToggleAsync(flags => flags with { Played = !flags.Played }, (feed, id, flags) => feed.SetPlayedAsync(id, flags.Played), refreshWatched: true);
                break;
            case Controls.DetailMoreAction.ToggleSeasonWatched:
                _ = ToggleSeasonWatchedAsync();
                break;
            case Controls.DetailMoreAction.GoToSeason:
                if (_detail is { SeriesId: { } seasonSeriesId, SeasonNumber: { } season })
                {
                    Frame.Navigate(typeof(DetailPage), new SeriesDetailEntry(seasonSeriesId, season, null));
                }
                break;
            case Controls.DetailMoreAction.GoToSeries:
                if (_detail?.SeriesId is { } seriesId)
                {
                    Frame.Navigate(typeof(DetailPage), seriesId);
                }
                break;
        }
    }

    /// <summary>More > Show Series Info: the hero returns to the series and its suggested episode.</summary>
    private async Task ShowSeriesInfoAsync()
    {
        if (_detail is not { IsSeries: true } detail) return;
        _seriesOverview = true;
        try
        {
            if (PlaySeasonTab() is { } tab) await SelectTabAsync(tab, preferredEpisodeId: detail.PlayTargetId);
            else ShowEditorial(detail, null);
        }
        catch (Exception ex)
        {
            Log.Error("Show series info", ex);
        }
    }

    private void HideMorePopover(bool restoreFocus)
    {
        MorePopover.Hide();
        PageScroller.IsEnabled = !SelectorMenu.IsOpen;
        if (restoreFocus)
        {
            FocusRetry.Until(Actions, () => !_active || MorePopover.IsOpen || FocusAction(MoreButton));
        }
    }

    public bool OnBack()
    {
        if (SynopsisReader.Dismiss()) return true;
        if (SelectorMenu.IsOpen)
        {
            DismissSelectorMenu();
            return true;
        }

        return MorePopover.Dismiss();
    }

    public void RestoreFocus() => RestoreSectionFocus();

    private async void OnWatchlistClick(object sender, RoutedEventArgs e) =>
        await ToggleAsync(flags => flags with { InWatchlist = !flags.InWatchlist }, (feed, id, flags) => feed.SetWatchlistAsync(id, flags.InWatchlist));

    private async Task ToggleSeasonWatchedAsync()
    {
        var season = _selectedTab?.Season;
        if (_busy || season is null || season.ContentId.Length == 0 || Session.Client is not { } client)
        {
            return;
        }

        _busy = true;
        ActionStatus.Text = string.Empty;
        try
        {
            // The existing Kiota watched/{id} endpoint accepts a season's content ID and
            // expands it server-side. Never fan out per-episode writes (TvItemDetailViewModel.kt).
            await client.Detail.SetPlayedAsync(season.ContentId, !season.Played);
            client.Detail.Forget(season.ContentId);
            await RefreshWatchedAsync();
        }
        catch (Exception ex)
        {
            Log.Error("Detail season watched", ex);
            ActionStatus.Text = "Couldn't update that. Try again.";
        }
        finally
        {
            _busy = false;
        }
    }

    /// <summary>Flips a flag at once and tells the server; puts it back if the server refuses.</summary>
    private async Task ToggleAsync(Func<ItemFlags, ItemFlags> change, Func<DetailFeed, string, ItemFlags, Task> send, bool refreshWatched = false)
    {
        if (_busy || _detail is not { } detail || Session.Client is not { } client)
        {
            return;
        }

        _busy = true;
        var before = detail.Flags;
        var after = change(before);
        _detail = detail with { Flags = after };
        ShowFlags(after);
        ActionStatus.Text = string.Empty;
        try
        {
            await send(client.Detail, detail.ContentId, after);
            client.Detail.Forget(detail.ContentId);
            if (refreshWatched)
            {
                await RefreshWatchedAsync();
            }
        }
        catch (Exception ex)
        {
            Log.Error("Detail toggle", ex);
            _detail = detail with { Flags = before };
            ShowFlags(before);
            ActionStatus.Text = "Couldn't update that. Try again.";
        }
        finally
        {
            _busy = false;
        }
    }

    private async Task RefreshWatchedAsync()
    {
        if (!_active || _detail is not { } detail || Session.Client is not { } client)
        {
            return;
        }

        try
        {
            // Aggregate flags and per-episode resume state come from the server after a
            // season/series mutation, including rewatches the container write leaves intact.
            client.Detail.Forget(detail.ContentId);
            var refreshed = await client.Detail.GetAsync(detail.ContentId).WaitAsync(_pageCancellation);
            if (!_active || _detail?.ContentId != detail.ContentId)
            {
                return;
            }

            _detail = refreshed;
            ShowFlags(refreshed.Flags);
            ShowPlayback();
            if (!detail.PlaysEpisodes)
            {
                return;
            }

            var seriesId = detail.IsSeries ? detail.ContentId : detail.SeriesId;
            if (seriesId is null)
            {
                return;
            }

            var seasons = await client.Detail.SeasonsAsync(seriesId, _pageCancellation);
            if (!_active) return;
            var selectedNumber = _selectedTab?.Season?.Number;
            var activeEpisode = _playEpisode?.ContentId;
            _tabs = seasons.Select(season => new SeasonView(season)).ToList();
            Seasons.ItemsSource = _tabs;
            var selected = _tabs.FirstOrDefault(tab => tab.Season?.Number == selectedNumber) ?? PlaySeasonTab();
            if (selected is not null)
            {
                await SelectTabAsync(selected, preferredEpisodeId: activeEpisode, reload: true);
            }
        }
        catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            // A successful write must not be rolled back just because its subsequent read failed.
            Log.Error("Detail watched refresh", ex);
            ActionStatus.Text = "Updated, but couldn't refresh episodes. Try again.";
        }
    }

    private void ShowError(string message)
    {
        AttachSynopsis(null);
        (Frame as PageFrame)?.ClearDetailHero(this);
        ErrorText.Text = message;
        PageScroller.Visibility = Visibility.Collapsed;
        ErrorPanel.Visibility = Visibility.Visible;
        RetryButton.Focus(FocusState.Programmatic);
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e) => await LoadAsync();

    private static T? FindChild<T>(DependencyObject parent) where T : DependencyObject
    {
        if (parent is T self)
        {
            return self;
        }

        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            if (FindChild<T>(VisualTreeHelper.GetChild(parent, i)) is { } match)
            {
                return match;
            }
        }

        return null;
    }
}

internal sealed record DetailLoadingEntry(string ContentId, string Type);
