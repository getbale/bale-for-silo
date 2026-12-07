using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private readonly RailView _trailersRail;
    private readonly RailView _similarRail;
    private IReadOnlyList<MediaCard> _similarCards = [];
    private CancellationTokenSource? _sectionLoad;
    private bool _similarLoaded;
    private bool _active;
    // Set on a page a title's More Like This rail opened (TvAppNavigation.kt openedFromRelatedRail).
    private bool _openedFromRelated;
    private int _focusGeneration;
    private bool _openingPerson;
    private readonly double _supportingSectionGap;
    private readonly Thickness _detailFactsInset;

    private void ShowSupportingSections(ItemDetail detail)
    {
        TrailersSection.ItemsSource = detail.Trailers.Select(card => new TrailerView(card, _artworkOwner,
            TrailersSection.CardWidth, UsesLayoutV2 ? LayoutV2.Wide.CardHeight : CompactLayout ? RailSlotLayout.HomeLandscape.CardHeight : 132)).ToList();
        TrailersSection.Visibility = detail.ShowsSupportingSections && detail.Trailers.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        TrailersSection.SetLayoutV2ItemCount(detail.Trailers.Count);
        DetailFacts.ItemsSource = detail.Details.Select((fact, index) => new DetailFactView(fact, index)).ToList();
        DetailsSection.Visibility = detail.ShowsSupportingSections && detail.Details.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        SimilarSection.Title = detail.SimilarTitle;
        UpdateCompactSupportingGaps();
    }

    private async Task LoadSimilarAsync(ItemDetail detail)
    {
        _sectionLoad?.Cancel();
        _sectionLoad?.Dispose();
        var load = _sectionLoad = new CancellationTokenSource();
        _similarLoaded = false;
        ShowSimilar([]);
        if (!detail.ShowsSupportingSections || detail.Type == "episode" || Session.Client is not { } client)
        {
            _similarLoaded = true;
            return;
        }

        try
        {
            var cards = await client.Detail.SimilarAsync(detail.ContentId, load.Token);
            if (!load.IsCancellationRequested && _active && _detail?.ContentId == detail.ContentId)
            {
                _similarLoaded = true;
                ShowSimilar(cards);
            }
        }
        catch (OperationCanceledException) when (load.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            // TvItemDetailScreen.kt omits an empty/failed recommendations section, not the hero.
            Log.Error("Detail similar", ex);
            if (!load.IsCancellationRequested && _active)
            {
                _similarLoaded = true;
                ShowSimilar([]);
            }
        }
    }

    private void ShowSimilar(IReadOnlyList<MediaCard> cards)
    {
        _similarCards = cards;
        _similarRail.Remembered = null;
        SimilarSection.ItemsSource = cards.Select(card => DetailPoster(card, SimilarSection.Title ?? string.Empty)).ToList();
        SimilarSection.Visibility = cards.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        // No heading count: SimilarAsync asks for twelve titles and the response carries no total (ui-spec §B.1).
        UpdateCompactSupportingGaps();
    }

    private void UpdateCompactSupportingGaps()
    {
        if (UsesLayoutV2)
        {
            UpdateV2SupportingGaps();
            return;
        }
        if (CompactDetail is not { } compact || _detail is not { } detail) return;

        // StackPanel.Spacing counts collapsed sections. Apply it only between visible rows. A series page opens on its
        // episode band (kept for an empty season), so its supporting rows always follow it. A leaf page's sections come
        // in the owner's first-row order (cast, trailers, then the poster rows) and the first visible one hangs from the
        // Detail line; a poster row comes first only without cast and trailers, risen to end on the bottom line.
        var leaf = !UsesSeriesLayout(detail);
        var nextGap = leaf ? compact.Screen.Unit
            : compact.DetailSecondSectionGap(compact.Episodes, compact.EpisodePlacement, _supportingSectionGap);
        var firstLeafSection = leaf;
        foreach (var child in SupportingSections.Children)
        {
            if (child is not FrameworkElement { Visibility: Visibility.Visible } section) continue;

            var gap = nextGap;
            nextGap = _supportingSectionGap;
            if (firstLeafSection && !ReferenceEquals(section, DetailsSection))
            {
                var (row, placement) = ReferenceEquals(section, CastSection) ? (compact.Cast, compact.CastPlacement)
                    : ReferenceEquals(section, TrailersSection) ? (compact.Trailers, compact.TrailersPlacement)
                    : (compact.Posters, compact.PosterFallbackPlacement);
                gap = placement.Gap;
                nextGap = compact.DetailSecondSectionGap(row, placement, _supportingSectionGap);
            }
            var inset = ReferenceEquals(section, DetailsSection) ? _detailFactsInset : default;
            section.Margin = new Thickness(inset.Left, inset.Top + gap, inset.Right, inset.Bottom);
            firstLeafSection = false;
        }
    }

    private void OnDetailsFocus(object sender, RoutedEventArgs e) => AnchorSection(DetailsSection);

    /// <summary>
    /// TvAppNavigation.kt navigateToTvRelatedItemDetail (238134a1b): the first pick from a title's More
    /// Like This rail pushes; a pick from a page such a rail opened replaces that page, so two Backs
    /// leave the chain. Picking the starting title again goes back to it; a repeat pick of the title
    /// on screen opens nothing.
    /// </summary>
    private void OpenSimilar(object item)
    {
        if (item is not CardView { Card: var card } || card.ContentId == _contentId) return;
        if (!_openedFromRelated)
        {
            RecordReturnRail(SimilarZone, _similarRail, item);
            NavigateWithReturn(typeof(DetailPage), new RelatedDetailEntry(card.ContentId));
            return;
        }

        var frame = Frame;
        if (frame.BackStack.Count > 0 && frame.BackStack[^1].Parameter is DetailReturnEntry start
            && start.Detail.ContentId == card.ContentId)
        {
            frame.GoBack();
            return;
        }

        // Replace this page: navigate, then drop the entry the navigation pushed for it.
        if (frame.Navigate(typeof(DetailPage), new RelatedDetailEntry(card.ContentId)) && frame.BackStack.Count > 0)
            frame.BackStack.RemoveAt(frame.BackStack.Count - 1);
    }

    private async Task OpenCastAsync(object item)
    {
        if (_openingPerson || item is not CastView view || Session.Client is not { } client)
        {
            return;
        }

        _openingPerson = true;
        try
        {
            var personId = await client.People.ResolveAsync(view.Member);
            if (_active && ReferenceEquals(client, Session.Client) && !string.IsNullOrWhiteSpace(personId))
            {
                RecordReturnRail(CastZone, _castRail, view);
                NavigateWithReturn(typeof(PersonPage), new PersonPageEntry(personId));
            }
        }
        catch (Exception ex)
        {
            Log.Error("Detail open person", ex);
        }
        finally
        {
            _openingPerson = false;
        }
    }

    /// <summary>Explicit section edges, rather than geometric fallback, enforce the TV's vertical-never-horizontal rule.</summary>
    private void MoveSectionFocus(DependencyObject? source, FocusNavigationDirection direction)
    {
        _focusGeneration++;
        var stops = new List<(DependencyObject Region, Func<bool> Focus)>();

        // TVDetailActions.swift (Apple 067e6cee; owner, 2026-11-18, not Android's selectorFocus): entering the hero
        // row from a season pill or a rail lands on the action last focused there, else Play.
        if (FocusableSynopsis is { } synopsis)
            stops.Add((synopsis, () => synopsis.Focus(FocusState.Keyboard)));
        stops.Add((Actions, () => FocusAction(HeroEntry(), FocusState.Keyboard)));
        if (EpisodesSection.Visibility == Visibility.Visible)
        {
            if (Seasons.Items.Count > 0)
            {
                stops.Add((Seasons, () => _seasonsRail.Focus(FocusState.Keyboard)));
            }

            if (_episodeCount > 0)
            {
                stops.Add((_episodesRail, () => _episodesRail.FocusItem(_episodesRail.Remembered ?? EpisodeViews.FirstOrDefault(), FocusState.Keyboard)));
            }
        }

        if (CastSection.Visibility == Visibility.Visible) stops.Add((_castRail, () => FocusRail(_castRail)));
        // TVSeriesDetailView.swift:302-309 places Collections before Trailers. TVMovieDetailView.swift:121-139
        // places Collections after Trailers and the optional Box Set section.
        var series = _detail?.IsSeries == true;
        if (_collectionsShown && series) stops.Add((CollectionsSection, () => FocusRail(_collectionsRail)));
        if (TrailersSection.Visibility == Visibility.Visible) stops.Add((_trailersRail, () => FocusRail(_trailersRail)));
        if (_collectionsShown && !series) stops.Add((CollectionsSection, () => FocusRail(_collectionsRail)));
        if (SimilarSection.Visibility == Visibility.Visible) stops.Add((_similarRail, () => FocusRail(_similarRail)));
        if (DetailsSection.Visibility == Visibility.Visible) stops.Add((DetailsSection, () => DetailsSection.Focus(FocusState.Keyboard)));
        var index = stops.FindIndex(stop => IsWithin(source, stop.Region));
        var next = index + (direction == FocusNavigationDirection.Up ? -1 : 1);
        if (index >= 0 && next >= 0 && next < stops.Count)
        {
            stops[next].Focus();
        }
    }

    private static bool FocusRail(RailView rail) => rail.FocusItem(rail.Remembered, FocusState.Keyboard);

    // TVMovieDetailView.swift:465 and TVSeriesDetailView.swift:1474 use 1.0 for trailers.
    private static void ApplyTrailerFocus(FrameworkElement root, bool focused)
    {
        if (root.FindName("TrailerFocusRing") is UIElement ring) ring.Opacity = focused ? 1 : 0;
        if (root.FindName("TrailerTitle") is TextBlock title) title.Opacity = focused ? 1 : 0.92;
        if (root.FindName("PlayScrim") is Border scrim) scrim.Opacity = focused ? 0.72 : 0.55;
    }

    /// <summary>A snapshot belongs to this exact stack entry; a per-type Frame cache cannot preserve nested Detail routes.</summary>
    private sealed record DetailReturnEntry(
        ItemDetail Detail,
        IReadOnlyList<SeasonChoice> Seasons,
        bool SeriesOverview,
        long? SelectedSeason,
        long? ShownSeason,
        IReadOnlyDictionary<int, EpisodeCard[]> Episodes,
        bool EpisodesLoading,
        string? PlayEpisodeId,
        PlaybackSelectionState PlaybackSelections,
        IReadOnlyList<MediaCard> Similar,
        bool SimilarLoaded,
        PlaybackReturnFocus? PlaybackFocus,
        bool OpenedFromRelated,
        DetailHeroAction? HeroAction,
        ItemCollectionsRow? Collections,
        PlaybackTreeReturn? TreeReturn,
        DetailTreeView TreeView,
        bool EpisodeTitleArt,
        Bale.Core.Settings.EpisodeImagePreference EpisodeImages);

    private void NavigateWithReturn(Type page, object parameter)
    {
        if (_detail is not { } detail)
        {
            return;
        }

        _playbackTreeReturn = new PlaybackTreeReturn();
        var saved = new DetailReturnEntry(detail, _tabs.Select(tab => tab.Season).OfType<SeasonChoice>().ToList(),
            _seriesOverview, _selectedTab?.Season?.Number, _shownSeason, _episodeSeasons.ToDictionary(entry => entry.Key, entry => entry.Value.Select(view => view.Episode).ToArray()),
            _seasonsLoading || _episodesLoading, _playEpisode?.ContentId, _playbackSelections,
            _similarCards, _similarLoaded, _returnPlaybackFocus, _openedFromRelated,
            _heroAction, _collections, _playbackTreeReturn,
            CaptureDetailTreeView(), _episodeTitleArt, _episodeImages);
        var frame = Frame;
        if (frame.Navigate(page, parameter) && frame.BackStack.Count > 0)
        {
            frame.BackStack[frame.BackStack.Count - 1] = new PageStackEntry(typeof(DetailPage), saved, null);
        }
    }

    private void RestoreEntry(DetailReturnEntry saved)
    {
        var rebuilt = saved.TreeReturn?.TakeRebuild() == true;
        _artworkOwner.PreparingFromDisk = rebuilt;
        _pendingDetailReturn = saved.TreeView;
        _detail = saved.Detail;
        _episodeTitleArt = saved.EpisodeTitleArt;
        _episodeImages = saved.EpisodeImages;
        _contentId = saved.Detail.ContentId;
        _openedFromRelated = saved.OpenedFromRelated;
        _returnPlaybackFocus = saved.PlaybackFocus;
        _playbackSelections = saved.PlaybackSelections;
        _heroAction = saved.HeroAction;
        ShowHero(saved.Detail);
        ShowCast(saved.Detail);
        ShowSupportingSections(saved.Detail);
        _similarLoaded = saved.SimilarLoaded;
        ShowSimilar(saved.Similar);
        ShowCollections(saved.Collections);
        if (saved.Detail.PlaysEpisodes)
        {
            _seriesOverview = saved.SeriesOverview;
            _tabs = saved.Seasons.Select(season => new SeasonView(season)).ToList();
            Seasons.ItemsSource = _tabs;
            _selectedTab = _tabs.FirstOrDefault(tab => tab.Season?.Number == saved.SelectedSeason) ?? PlaySeasonTab();
            _shownSeason = saved.ShownSeason;
            EpisodesSection.Visibility = Visibility.Visible;
            foreach (var (index, episodes) in saved.Episodes)
                _episodeSeasons[index] = MakeEpisodeViews(episodes);
            if (SeasonIndex(_shownSeason) is var shown && shown >= 0) PublishEpisodeWindow(shown, anchor: null);
            var current = EpisodeViews.FirstOrDefault(view => view.Episode.ContentId == saved.PlayEpisodeId);
            _episodesRail.Remembered = current;
            if (current is not null) PlaceEpisode(current, (_episodesRail.Layout.VisibleSlots - 1) / 2, focus: false);
            SetPlayEpisode(current?.Episode);
            UpdateTabs();
            ShowEditorial(saved.Detail, ShowingSeriesOverview ? null : _playEpisode);
            SetEpisodesLoading(false);
            // Cast/related navigation is available while seasons load. Resume an unfinished rail, not an empty snapshot.
            if (saved.EpisodesLoading) _ = ResumeSeasonsAsync();
            else QueueEpisodeNeighbours();
        }

        RestoreDetailRailPositions(saved.TreeView.Cards);
        LoadingRing.Visibility = Visibility.Collapsed;
        _ = RefreshRowsAsync();
        if (rebuilt)
        {
#if DEBUG_SERVER
            DebugUiMemory.State.Count(DebugUiCounter.PlaybackDetailRebuilt);
#endif
            Log.Info("Detail: tree rebuilt (playback return)");
        }
        // PageFrame restores return focus after layout, before revealing this page.
        if (saved.PlaybackFocus is { } playback) _ = RefreshAfterPlaybackAsync(playback);

        async Task ResumeSeasonsAsync()
        {
            if (rebuilt && Frame is PageFrame frame) await frame.WhenTransitionSettledAsync();
            if (!_active || Session.Client is not { } client) return;
            if (_selectedTab is { } selected)
                await SelectTabAsync(selected, preferredEpisodeId: saved.PlayEpisodeId);
            else await LoadSeasonsAsync(client.Detail, saved.Detail, entry: null, saved.SeriesOverview);
        }

        async Task RefreshRowsAsync()
        {
            if (rebuilt && Frame is PageFrame frame) await frame.WhenTransitionSettledAsync();
            if (!_active) return;
            if (!_similarLoaded) _ = LoadSimilarAsync(saved.Detail);
            // TvItemDetailViewModel.refreshOnReturn: a collection edited elsewhere shows on return.
            await LoadCollectionsAsync(saved.Detail);
        }
    }

    private void RestoreSectionFocus()
    {
        var generation = ++_focusGeneration;
        var zone = _returnPlaybackFocus?.EpisodeId is not null ? FocusMap.Episodes : _pendingDetailReturn?.Cards.FocusedZone;
        _restoringDetailFocus = true;
        try
        {
            RestoreDetailPagePosition();
            if (zone is not null)
            {
                var rail = DetailRails().FirstOrDefault(entry => entry.Zone == zone).Rail;
                var target = zone == FocusMap.Episodes && _returnPlaybackFocus?.EpisodeId is { } episodeId
                    ? EpisodeViews.FirstOrDefault(view => view.Episode.ContentId == episodeId)
                    : rail?.Remembered;
                if (target is not null && rail is not null && rail.FocusItem(target, FocusState.Programmatic))
                {
                    if (rail.ContainerFor(target) is { } container) ApplyCardFocus(container, focused: true);
                    return;
                }
            }

            var action = _returnPlaybackFocus is { StartOver: true } && StartOverButton.Visibility == Visibility.Visible
                ? StartOverButton : _returnPlaybackFocus is null ? HeroEntry() : PlayButton;
            FocusRetry.Until(PageContent, () => !_active || generation != _focusGeneration || FocusAction(action)
                || PlayButton.Focus(FocusState.Programmatic));
        }
        finally
        {
            _pendingDetailReturn = null;
            _restoringDetailFocus = false;
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        SynopsisReader.Hide();
        AttachSynopsis(null);
        _pageWork.Cancel();
        StopSeasonDwell();
        StopSeasonScroll();
        StopSeasonTabMotions();
        _logoGrace.Stop();
        HideSelectorMenu(restoreFocus: false);
        HideMorePopover(restoreFocus: false);
        _playbackLoadVersion++;
        _episodeLoadVersion++;
        _sectionLoad?.Cancel();
        _collectionsLoad?.Cancel();
        base.OnNavigatedFrom(e);
    }
}

/// <summary>A detail route opened from another title's More Like This rail.</summary>
internal sealed record RelatedDetailEntry(string ContentId);
