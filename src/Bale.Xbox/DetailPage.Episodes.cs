using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    // Only the five seasons around the shown season hold episode data (PM-Series-6, TM-11).
    // View models survive inserts and evictions by identity; their stills exist only on realized cards.
    private readonly Dictionary<int, List<EpisodeView>> _episodeSeasons = [];
    private readonly Dictionary<int, Task<IReadOnlyList<EpisodeCard>?>> _episodeReads = [];
    private readonly HashSet<int> _failedNeighbours = [];
    private EpisodeSeasonWindow _episodeWindow;
    private int[] _displayedSeasonCounts = [];
    private bool _episodeTitleArt = true;
    private EpisodeImagePreference _episodeImages;
    private int _episodeStart;
    private int _episodeCount;
    private bool _prefetchScheduled;
    private bool _placingEpisodeSelection;

    private IEnumerable<EpisodeView> EpisodeViews => _episodesRail.Cards.OfType<EpisodeView>();

    private int SeasonIndex(long? number) => _tabs.FindIndex(tab => tab.Season?.Number == number);

    private EpisodeSeasonWindow PlanEpisodeWindow(int shown) => EpisodeSeasonWindow.Plan(
        Enumerable.Range(0, _tabs.Count).Select(index => _episodeSeasons.TryGetValue(index, out var views) ? views.Count : -1).ToArray(),
        shown);

    private List<EpisodeView> MakeEpisodeViews(IEnumerable<EpisodeCard> episodes) =>
        episodes.Select(episode => new EpisodeView(episode, episode.ContentId == _playEpisode?.ContentId, _artworkOwner,
            _episodesRail.Layout.CardWidth, _episodesRail.Layout.CardHeight, UsesLayoutV2, _detail, _episodeTitleArt, _episodeImages)).ToList();

    private void PublishEpisodeWindow(int shown, EpisodeView? anchor)
    {
        _episodeWindow = PlanEpisodeWindow(shown);
        foreach (var index in _episodeSeasons.Keys.Where(index => !_episodeWindow.Wants(index)).ToArray())
            _episodeSeasons.Remove(index);

        var cards = new List<object>();
        AddSkeletons(_episodeWindow.FetchLeft);
        _episodeStart = cards.Count;
        _displayedSeasonCounts = new int[_episodeWindow.LoadedEnd - _episodeWindow.LoadedFirst];
        for (var index = _episodeWindow.LoadedFirst; index < _episodeWindow.LoadedEnd; index++)
        {
            var views = _episodeSeasons[index];
            _displayedSeasonCounts[index - _episodeWindow.LoadedFirst] = views.Count;
            cards.AddRange(views);
        }
        _episodeCount = cards.Count - _episodeStart;
        AddSkeletons(_episodeWindow.FetchRight);
        _episodesRail.ReplaceWindow(cards, anchor);

        void AddSkeletons(int? index)
        {
            if (index is not { } pending || _failedNeighbours.Contains(pending)) return;
            var count = (int)Math.Clamp(_tabs[pending].Season?.EpisodeCount ?? 0, 1, _episodesRail.Layout.VisibleSlots - 1);
            for (var i = 0; i < count; i++) cards.Add(RailView.Placeholder);
        }
    }

    private EpisodeView? FirstEpisode(int season)
    {
        var range = EpisodeSeasonWindow.Cards(_displayedSeasonCounts, season - _episodeWindow.LoadedFirst);
        return range is { } cards && cards.Start.Value < cards.End.Value
            ? _episodesRail.CardAt(_episodeStart + cards.Start.Value) as EpisodeView : null;
    }

    private async Task SelectTabAsync(SeasonView tab, string? preferredEpisodeId = null, bool focusEntry = false,
        bool reload = false, bool firstEpisode = false, bool playbackReturn = false)
    {
        var index = _tabs.IndexOf(tab);
        if (index < 0 || tab.Season is not { } season || _detail is not { } detail) return;
        var version = ++_episodeLoadVersion;
        var focusGeneration = _focusGeneration;
        _selectedTab = tab;
        UpdateTabs();
        if (reload || !_episodeSeasons.ContainsKey(index))
        {
            SetEpisodesLoading(true);
            var episodes = await ReadEpisodeSeasonAsync(index);
            if (!_active || version != _episodeLoadVersion) return;
            if (episodes is null)
            {
                var previous = SeasonIndex(_shownSeason);
                if (previous >= 0) _selectedTab = _tabs[previous];
                UpdateTabs();
                SetEpisodesLoading(false);
                QueueEpisodeNeighbours();
                return;
            }

            // Preserve the realized card identities during a progress read.
            var previousViews = _episodeSeasons.GetValueOrDefault(index)?.ToDictionary(view => view.Episode.ContentId);
            var views = new List<EpisodeView>(episodes.Count);
            foreach (var episode in episodes)
            {
                if (previousViews?.GetValueOrDefault(episode.ContentId) is { } view)
                {
                    view.Update(episode);
                    views.Add(view);
                }
                else views.AddRange(MakeEpisodeViews((EpisodeCard[])[episode]));
            }
            _episodeSeasons[index] = views;
        }

        if (playbackReturn && !_episodeSeasons[index].Any(view => view.Episode.ContentId == preferredEpisodeId))
        {
            if (SeasonIndex(_shownSeason) is var previousIndex && previousIndex >= 0)
                _selectedTab = _tabs[previousIndex];
            _episodeSeasons.Remove(index);
            UpdateTabs();
            SetEpisodesLoading(false);
            QueueEpisodeNeighbours();
            return;
        }
        _failedNeighbours.Remove(index);
        var focused = _episodesRail.ItemAtSource(FocusManager.GetFocusedElement() as DependencyObject) as EpisodeView;
        var anchor = focused ?? _episodesRail.Remembered as EpisodeView;
        _shownSeason = season.Number;
        var viewsInSeason = _episodeSeasons[index];
        var target = preferredEpisodeId is null ? null : viewsInSeason.Find(view => view.Episode.ContentId == preferredEpisodeId);
        if (!firstEpisode && target is null)
        {
            var suggested = DetailEpisodes.NextUp(viewsInSeason.Select(view => view.Episode).ToArray());
            target = viewsInSeason.Find(view => view.Episode.ContentId == suggested?.ContentId);
        }

        _placingEpisodeSelection = true;
        try
        {
            PublishEpisodeWindow(index, anchor);
            target ??= FirstEpisode(index);
            _episodesRail.Remembered = target;
            SetPlayEpisode(target?.Episode);
            _routedEpisode = null;
            ShowEditorial(_detail ?? detail, ShowingSeriesOverview ? null : _playEpisode);
            SetEpisodesLoading(false);
            if (target is not null)
            {
                var slot = playbackReturn && anchor is not null && _episodesRail.IndexOf(anchor) is var anchorIndex && anchorIndex >= 0
                    ? RailRealization.SlotOf(anchorIndex, _episodesRail.Offset, _episodesRail.Layout.Pitch)
                    : firstEpisode ? 0 : (_episodesRail.Layout.VisibleSlots - 1) / 2;
                var focus = !playbackReturn && (focused is not null || focusEntry && target.Episode.ContentId == preferredEpisodeId)
                    && focusGeneration == _focusGeneration;
                PlaceEpisode(target, slot, focus);
            }
        }
        finally { _placingEpisodeSelection = false; }
        QueueEpisodeNeighbours();
    }

    private void PlaceEpisode(EpisodeView target, int slot, bool focus)
    {
        var index = _episodesRail.IndexOf(target);
        if (index < 0) return;
        var pitch = _episodesRail.Layout.Pitch;
        var offset = _episodesRail.Layout.SnapOffset(_episodesRail.Count, (index - slot) * pitch);
        var position = new FocusMemoryPosition(index, slot, offset);
        _episodesRail.PlaceAt(position);
        if (!focus) return;
        UpdateLayout();
        if (_episodesRail.FocusItem(target, FocusState.Keyboard)) return;

        // An episode route can resolve before the incoming page's first layout. The offset is already
        // placed; only the initial XAML focus waits for the page to be connected (PM-Series-1, FR-10).
        var generation = _focusGeneration;
        var version = _episodeLoadVersion;
        FocusRetry.Until(_episodesRail, () => !_active || generation != _focusGeneration
            || version != _episodeLoadVersion || _episodesRail.FocusItem(target, FocusState.Keyboard));
    }

    private async Task<IReadOnlyList<EpisodeCard>?> ReadEpisodeSeasonAsync(int index)
    {
        if (_episodeReads.TryGetValue(index, out var pending)) return await pending;
        if (_detail is not { } detail || Session.Client is not { } client || _tabs[index].Season is not { } season)
            return null;
        var series = detail.IsSeries ? detail.ContentId : detail.SeriesId;
        if (series is null) return [];
        var read = FetchAsync(client.Detail, series, season.Number);
        _episodeReads.Add(index, read);
        try { return await read; }
        finally { _episodeReads.Remove(index); }

        async Task<IReadOnlyList<EpisodeCard>?> FetchAsync(DetailFeed feed, string seriesId, long number)
        {
            try { return await feed.EpisodesAsync(seriesId, number, _pageCancellation); }
            catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { return null; }
            catch (Exception ex) { Log.Error("Detail episodes", ex); return null; }
        }
    }

    // Post this after RailView finishes its focus event and starts the key step's animation.
    private async void QueueEpisodeNeighbours()
    {
        if (_prefetchScheduled || !_active) return;
        _prefetchScheduled = true;
        try
        {
            await Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
            {
                _prefetchScheduled = false;
                var shown = SeasonIndex(_shownSeason);
                if (!_active || _episodesLoading || shown < 0 || !_episodeSeasons.ContainsKey(shown)) return;
                var plan = PlanEpisodeWindow(shown);
                if (plan != _episodeWindow)
                    PublishEpisodeWindow(shown, _episodesRail.Remembered as EpisodeView);
                if (plan.FetchLeft is { } left) StartEpisodeNeighbour(left);
                if (plan.FetchRight is { } right) StartEpisodeNeighbour(right);
            });
        }
        catch (Exception ex)
        {
            _prefetchScheduled = false;
            Log.Error("Detail episode window", ex);
        }
    }

    private void StartEpisodeNeighbour(int index)
    {
        if (!_failedNeighbours.Contains(index) && !_episodeReads.ContainsKey(index)) _ = LoadEpisodeNeighbourAsync(index);
    }

    private async Task LoadEpisodeNeighbourAsync(int index)
    {
        try
        {
            var episodes = await ReadEpisodeSeasonAsync(index);
            var shown = SeasonIndex(_shownSeason);
            if (!_active || _episodesLoading || shown < 0 || !PlanEpisodeWindow(shown).Wants(index)) return;
            if (episodes is null) _failedNeighbours.Add(index);
            else _episodeSeasons[index] = MakeEpisodeViews(episodes);
            PublishEpisodeWindow(shown, _episodesRail.Remembered as EpisodeView);
            SetEpisodesLoading(false);
            QueueEpisodeNeighbours();
        }
        catch (Exception ex) { Log.Error("Detail episode neighbour", ex); }
    }

    // FR-11: a stalled edge may retry a failed read. This press never requests a focus move.
    private void RetryEpisodeNeighbour(int direction)
    {
        var pending = direction < 0 ? _episodeWindow.FetchLeft : _episodeWindow.FetchRight;
        if (pending is { } index && _failedNeighbours.Remove(index)) StartEpisodeNeighbour(index);
    }

    private void OnEpisodeFocused(EpisodeView? view)
    {
        if (view is null || _detail is not { } detail || _placingEpisodeSelection) return;
        var seasonIndex = EpisodeSeasonWindow.SeasonAt(_displayedSeasonCounts,
            _episodesRail.IndexOf(view) - _episodeStart);
        if (seasonIndex < 0) return;
        var tab = _tabs[_episodeWindow.LoadedFirst + seasonIndex];
        _seriesOverview = false;
        _shownSeason = tab.Season?.Number;
        if (!ReferenceEquals(tab, _selectedTab))
        {
            // PM-Series-4: crossing the boundary selects the tab and cancels any older tab request.
            _episodeLoadVersion++;
            _selectedTab = tab;
            UpdateTabs();
            SetEpisodesLoading(false);
        }
        SetPlayEpisode(view.Episode);
        ShowEditorial(detail, view.Episode);
        QueueEpisodeNeighbours();
    }
}
