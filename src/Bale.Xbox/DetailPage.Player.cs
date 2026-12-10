using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private bool _openingPlayback;
    private PlaybackReturnFocus? _returnPlaybackFocus;

    private sealed record PlaybackReturnFocus(string ContentId, string? EpisodeId, bool StartOver);

    private async Task OpenPlayerAsync(string targetId, double? overridePosition, bool fromEpisode)
    {
        if (_openingPlayback || !_active || _detail is not { } owner || Session.Client is not { } client) return;
        _openingPlayback = true;
        var profile = client.ProfileId;
        try
        {
            ActionStatus.Text = string.Empty;
            // TvVideoPlaybackStarter.kt needs the episode's versions/user-data, never the container's.
            // Reuse the exact selector inventory when loaded, otherwise join its cached detail load.
            var playable = PlaybackDetail is { } current && current.ContentId == targetId
                ? current : await client.Detail.GetAsync(targetId);
            if (!_active || _detail?.ContentId != owner.ContentId || !ReferenceEquals(client, Session.Client)
                || profile != client.ProfileId || (!fromEpisode && PlayTargetId != targetId)) return;
            if (playable.PlaysEpisodes) return;
            // The item detail lacks episode_number_end: carry the season row's range into the player's title.
            if (playable.Type == "episode" && EpisodeViews.FirstOrDefault(view => view.Episode.ContentId == targetId)
                    is { Episode.EpisodeNumberEnd: { } rangeEnd })
                playable = playable with { EpisodeNumberEnd = rangeEnd };
            var selection = LaunchSelection(playable, _playbackSelections.For(playable), _playbackSelections.PendingAudioChoiceFor(playable));
            _returnRail = null;
            if (fromEpisode && EpisodeViews.FirstOrDefault(view => view.Episode.ContentId == targetId) is { } episode)
                RecordReturnRail(FocusMap.Episodes, _episodesRail, episode);
            _returnPlaybackFocus = new(targetId, fromEpisode ? targetId : null, overridePosition == 0.0);
            // ShellPage.OpenDetail already pushed Detail into the root PageFrame. Its own Frame
            // therefore covers all shell chrome and keeps Back on this exact Detail stack entry.
#if DEBUG_SERVER
            var request = new PlayerRequest(playable, selection, overridePosition);
            // Explicit debug start= is a source-time command, like seek, with no resume rewind.
            if (_debugExactStart) request = request with { SuppressResumeRewind = true };
            NavigateWithReturn(typeof(PlayerPage), request);
#else
            NavigateWithReturn(typeof(PlayerPage), new PlayerRequest(playable, selection, overridePosition));
#endif
        }
        catch (Exception ex)
        {
            Log.Info($"Detail player handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            if (_active) ActionStatus.Text = "Couldn't load playback details. Try again.";
        }
        finally { _openingPlayback = false; }
    }

    /// <summary>
    /// TvItemDetailScreen.kt: start on exactly what the Subtitles value shows, Auto preview included. An absent V3
    /// subtitle index means Off, so leaving Auto unresolved started without subtitles.
    /// </summary>
    private PlaybackSelection LaunchSelection(ItemDetail playable, PlaybackSelection selection, PendingSeriesAudioChoice? pendingAudio)
    {
        var version = PlaybackFormatting.SelectDisplayVersion(playable, selection);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, _preferredAudioLanguage,
            _audioSelectionCapabilities, pendingAudio);
        return selection with
        {
            SubtitleIndex = PlaybackSummaryValues.SubtitleLaunchIndex(playable, selection.FileId, selection.AudioIndex,
                selection.SubtitleIndex, automaticAudioResolutionKnown: _audioSelectionCapabilities is not null,
                automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: _subtitleAutoContext,
                selectedEditionId: selection.EditionId),
        };
    }

    // PM-Series-5. PageFrame awaits this on Back before restoring focus or revealing Detail.
    internal async Task PreparePlaybackReturnAsync(TimeSpan refreshBudget, CancellationToken cancellation)
    {
        if (_returnPlaybackFocus is not { } playback || _detail is not { } owner || Session.Client is not { } client) return;
        var profile = client.ProfileId;
        bool Current() => _active && _detail?.ContentId == owner.ContentId && ReferenceEquals(client, Session.Client)
            && client.ProfileId == profile;

        var previousSeason = _shownSeason;
        var seriesId = owner.IsSeries ? owner.ContentId : owner.SeriesId;
        if (!owner.PlaysEpisodes) seriesId = null;
        if (seriesId is not null)
            await PrepareSeriesPlaybackLandingAsync(playback, client.Detail, seriesId, cancellation);
        if (!Current() || cancellation.IsCancellationRequested) return;

        // The player has already awaited its stop. Refresh during Back preparation, so the restored
        // snapshot does not stay on screen until the fade and a chain of catalog requests finish.
        var refresh = RefreshAfterPlaybackAsync(playback, owner, client, Current);
        if (seriesId is not null)
        {
            refresh = Task.WhenAll(refresh, RefreshEpisodesAfterPlaybackAsync(client.Detail, seriesId, previousSeason, Current));
            _ = RefreshSeasonsAsync(client, seriesId, Current);
        }
        // As with a section read, a slow server may finish after the transition. Keep that wait bounded.
        try { await refresh.WaitAsync(refreshBudget, cancellation); }
        catch (TimeoutException) { }
    }

    private async Task PrepareSeriesPlaybackLandingAsync(PlaybackReturnFocus playback, DetailFeed feed, string seriesId,
        CancellationToken cancellation)
    {
        if (SeriesReturn.Take(seriesId) is not { } landing) return;
        var generation = _focusGeneration;
        try
        {
            if (landing is { UnresolvedFinishedEpisodeNumber: { } episode, SeasonNumber: { } completedSeason })
            {
                async Task<IReadOnlyList<EpisodeCard>> Episodes(long number)
                {
                    var index = SeasonIndex(number);
                    if (_episodeSeasons.TryGetValue(index, out var views)) return views.Select(view => view.Episode).ToArray();
                    return await feed.EpisodesAsync(seriesId, number, cancellation);
                }

                var next = await PlaybackUpNext.NextForReturnAsync(completedSeason, episode,
                    () => _tabs.Count > 0
                        ? Task.FromResult<IReadOnlyList<SeasonChoice>>(_tabs.Select(tab => tab.Season).OfType<SeasonChoice>().ToArray())
                        : feed.SeasonsAsync(seriesId, cancellation),
                    Episodes, landing.EpisodeId);
                if (next is not null) landing = new(seriesId, next.ContentId, next.SeasonNumber);
            }

            if (!_active || cancellation.IsCancellationRequested || _focusGeneration != generation
                || landing.EpisodeId == playback.ContentId) return;
            var season = SeasonIndex(landing.SeasonNumber);
            if (season < 0) return;
            var alreadyLoaded = _episodeSeasons.TryGetValue(season, out var loaded);
            _seriesOverview = false;
            await SelectTabAsync(_tabs[season], preferredEpisodeId: landing.EpisodeId, playbackReturn: true,
                reload: alreadyLoaded && !loaded!.Any(view => view.Episode.Plays(landing.EpisodeId)));
            if (_active && _focusGeneration == generation && _playEpisode is { } landed && landed.Plays(landing.EpisodeId))
                _returnPlaybackFocus = playback with { EpisodeId = landed.ContentId };
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex) { Log.Error("Detail playback return", ex); }
    }

    private async Task RefreshAfterPlaybackAsync(PlaybackReturnFocus playback, ItemDetail owner, SiloClient client,
        Func<bool> current)
    {
        // silo-roku 3ae62aa: a player that saved a track it played as this series' or movie's preference is newer than the
        // page's own picks of that kind. They go back to Auto, and the reads below bring the choices the server now holds.
        var tracks = TrackChoiceReturn.Take(PlaybackTrackChoices.OwnerId(owner));
        var trackRevision = _trackChoiceRevision;
        if (tracks is not null)
        {
            _playbackSelections.ForgetTrackPicks(tracks);
            ShowPlaybackSummary();
        }
        try
        {
            // tvOS settlePendingWrites: the player's writes land before the page reads its choices again.
            if (tracks is not null) await client.Detail.WhenTrackChoicesSavedAsync(DetailFeed.TrackChoiceSettleTimeout);
            if (!current()) return;
            client.Detail.Forget(playback.ContentId);
            client.Detail.Forget(owner.ContentId);
            var refreshed = await client.Detail.GetAsync(owner.ContentId);
            if (!current() || _busy) return;
            // Keep mounted selectors/rails and newer page picks. Only progress/flags and the Auto
            // last-file hint changed while the player owned this stack entry (TvItemDetailViewModel.kt).
            _detail = _detail! with
            {
                ResumeSeconds = refreshed.ResumeSeconds,
                PlaybackPositionSeconds = refreshed.PlaybackPositionSeconds,
                LastFileId = refreshed.LastFileId,
                LastEditionKey = refreshed.LastEditionKey,
                Flags = refreshed.Flags,
            };
            // ...and, after a player saved a track, the choices the server resolves now, as RefreshPlaybackChoicesAsync
            // takes them after a page pick, unless a page pick since owns them. A series re-reads its Play episode below.
            if (tracks is not null && !owner.PlaysEpisodes && trackRevision == _trackChoiceRevision)
            {
                _detail = _detail with
                {
                    Versions = refreshed.Versions,
                    PlaybackVariants = refreshed.PlaybackVariants,
                    EffectiveSubtitleLanguage = refreshed.EffectiveSubtitleLanguage,
                    EffectiveSubtitleMode = refreshed.EffectiveSubtitleMode,
                    EffectiveShowForcedSubtitles = refreshed.EffectiveShowForcedSubtitles,
                    EffectiveSubtitleTrackSignature = refreshed.EffectiveSubtitleTrackSignature,
                };
            }
            ShowFlags(_detail.Flags);
            _nextUpPlaybackTargetId = null;
            ShowPlayback();
            RestorePlayFocusIfStartOverHidden();
        }
        catch (Exception ex)
        {
            // Returning/focus must not fail just because the progress read is temporarily offline.
            Log.Info($"Detail playback refresh type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
    }

    private async Task RefreshEpisodesAfterPlaybackAsync(DetailFeed feed, string seriesId, long? previousSeason,
        Func<bool> current)
    {
        var shown = _shownSeason ?? previousSeason;
        if (shown is null) return;
        try
        {
            // The Play label belongs to the rail's episode. Refresh it independently of the
            // owner detail and season rollup, including the old season when Up Next moved the rail.
            var episodes = await feed.EpisodesAsync(seriesId, shown.Value, _pageCancellation);
            if (!current() || _busy) return;
            if (previousSeason is { } previous && shown != previous)
                episodes = episodes.Concat(await feed.EpisodesAsync(seriesId, previous, _pageCancellation)).ToArray();
            if (!current() || _busy) return;
            var byId = episodes.ToDictionary(episode => episode.ContentId);
            foreach (var view in EpisodeViews)
            {
                if (byId.TryGetValue(view.Episode.ContentId, out var episode)) view.Update(episode);
            }
            if (EpisodeViews.FirstOrDefault(view => view.Episode.ContentId == _playEpisode?.ContentId) is { } active)
                SetPlayEpisode(active.Episode);
            RestorePlayFocusIfStartOverHidden();
        }
        catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Detail episode refresh type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
    }

    private void RestorePlayFocusIfStartOverHidden()
    {
        if (ReferenceEquals(FocusManager.GetFocusedElement(), StartOverButton)
            && StartOverButton.Visibility != Visibility.Visible) FocusAction(PlayButton);
    }

    /// <summary>
    /// Android b7cc29ec8: after playback the series page reads its seasons again, not only the episodes, so a season
    /// the viewer just finished offers Mark Unwatched. Watched state only: tabs keep their order and focus.
    /// </summary>
    private async Task RefreshSeasonsAsync(SiloClient client, string seriesId, Func<bool> current)
    {
        try
        {
            var seasons = await client.Detail.SeasonsAsync(seriesId, _pageCancellation);
            if (!current()) return;
            foreach (var season in seasons)
            {
                _tabs.FirstOrDefault(tab => tab.Season?.Number == season.Number)?.Refresh(season);
            }
            UpdateTabs();
        }
        catch (OperationCanceledException) when (_pageCancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Detail season refresh type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
    }
}
