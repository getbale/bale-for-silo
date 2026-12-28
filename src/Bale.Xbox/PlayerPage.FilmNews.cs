using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media.Playback;

namespace Bale.Xbox;

/// <summary>What the page does as something happens to its film: opened, playing, waiting, broken, at its end.</summary>
public sealed partial class PlayerPage
{
    /// <summary>On the UI thread. Nothing more comes of a film that was closed, and nothing counts of one that another replaced.</summary>
    private void HearOfFilm(FilmPlayer player, FilmNews news)
    {
        if (_attempt is not { Media: { } media } attempt || !ReferenceEquals(media.Player, player)) return;
        switch (news.Kind)
        {
            case FilmNewsKind.Opened:
                if (IsCurrent(attempt, media) && !media.FailureQueued) FilmOpened(attempt, media, player, news);
                break;
            case FilmNewsKind.NotOpened:
                var failure = news.Failure!;
                QueueFailure(attempt, media, failure.HResult, isDecoder: false, failure.IsNetwork);
                break;
            case FilmNewsKind.Broke:
                FilmBroke(attempt, media, news.Failure!);
                break;
            case FilmNewsKind.WrongPicture:
                QueueFailure(attempt, media, 0, isDecoder: false, isNetwork: false);
                break;
            case FilmNewsKind.Runs:
                if (IsCurrent(attempt, media) && !media.FailureQueued) UpdatePlaybackState(attempt, media);
                break;
            case FilmNewsKind.PictureSize:
                UpdateSubtitleLayout();
                break;
            case FilmNewsKind.Ended:
                if (IsCurrent(attempt, media)) FilmEnded(attempt, media);
                break;
            case FilmNewsKind.Button:
                SystemControl(news.Button);
                break;
#if DEBUG_SERVER
            case FilmNewsKind.WaitBegan or FilmNewsKind.WaitEnded:
                if (IsCurrent(attempt, media) && !media.FailureQueued) RecordBuffering(media, news);
                break;
            case FilmNewsKind.Observes:
                ObserveFrames(media, news.Observer);
                break;
#endif
        }
    }

    private void FilmOpened(Attempt attempt, Mount media, FilmPlayer player, FilmNews news)
    {
#if DEBUG_SERVER
        // bale-debug.sh start-budget hang=ready: the film's open is never seen, so the mount never starts.
        if (media.DebugHang == "ready")
        {
            Log.Info("player: debug start-budget hang: MediaOpened ignored");
            return;
        }
        if (DebugRefusesOpened(attempt, media)) return;
#endif
        try
        {
            // Only a stream whose decoder opened hands over pictures.
            if (media.SubtitleStreamIndex is not null) _subtitles.FoundStreams(media.Number, news.SubtitleStreams);
            // Before Play: the subtitle_embedded_failed replan keeps this session and position.
            if (_subtitles.Opened(media.Number, attempt.Replanned))
            {
                AskForAnotherSubtitle(attempt, media);
                return;
            }
            media.Opened = true;
            Log.Info("player: opened");
            // A pick made in the player is the viewer's choice once a plan that plays it opens: the track change's own
            // remount, or a later plan that asks for it again (PlayerPage.Tracks.cs).
            SaveTrackPicks(attempt);
#if DEBUG_SERVER
            ReadTrackVideoMediaType(media);
            RefreshStats(attempt);
            media.Picture?.DebugCount(media.Opens.Engine.Code);
#endif
            // The video's size is known from here; FilmNewsKind.PictureSize covers later changes.
            UpdateSubtitleLayout();
            if (media.StartPaused) media.Started = true;
            else player.Play();
            UpdatePlaybackState(attempt, media);
            media.Opening.TrySetResult(true);
        }
        catch (Exception ex)
        {
            LogFailure("opened", ex);
            QueueFailure(attempt, media, ex.HResult, isDecoder: false, IsNetworkFailure(ex));
        }
    }

    private void FilmBroke(Attempt attempt, Mount media, FilmFailedException failure)
    {
        var reads = media.Film.Reads().Forward;
        // An interrupted forward-only response is a lost connection, not a failed route.
        if (reads is { Faulted: true })
        {
            _bufferingSignals.NoteMediaRequestFailed();
            QueueProgressiveReconnect(attempt, media, "transport");
        }
        // A mount past the media's end fails for want of media: the title ended there.
        else if (!media.Started && reads is { EndedWithoutMedia: true }) EndAtEmptyTail(attempt, media);
        else QueueFailure(attempt, media, failure.HResult, failure.IsDecoder, failure.IsNetwork);
    }

    private void FilmEnded(Attempt attempt, Mount media)
    {
        // Protocol §4: a progressive response that did not end cleanly is a transport failure,
        // never the end of the title. Reopen it where it stopped (§6.2) instead of leaving.
        if (media.Film.Reads().Forward is { Completed: false }) QueueProgressiveReconnect(attempt, media, "incomplete");
        // A direct play's range stream gave up (its retry window spent, or a final status): FFmpeg read the failed
        // read as the end of the file. A transport stall, never the end of the title: one same-plan remount, then
        // the replan with every claim kept, then the error with Retry (PlaybackTransportStall).
        else if (media.ReadFailed)
        {
            Log.Info("player: media ended after a failed range read; treating it as a transport stall");
            QueueFailure(attempt, media, 0, isDecoder: false, isNetwork: true, PlaybackTransportStall.Failure);
        }
        else EndFilm();
    }

    private void UpdatePlaybackState(Attempt attempt, Mount media)
    {
        var session = media.Player!.PlaybackSession;
        var state = session.PlaybackState;
        // ExoPlayer stays STATE_BUFFERING from prepare until ready, so PlayerSpinnerVisibility.kt sees
        // one continuous load. The player reports Paused right after Play() and, after a start seek,
        // a brief Playing before Buffering; either restarted the 500 ms show delay mid-load. The first
        // load lasts until the clock moves while Playing (OnTick re-polls until then). Measure from the
        // first Playing sample, not StartPosition: the seek may land on an earlier keyframe.
        if (media.Opened && !media.Started && state == MediaPlaybackState.Playing)
        {
            var position = session.Position.TotalSeconds;
            media.PlayingFrom ??= position;
            if (position > media.PlayingFrom.Value + 0.05) media.Started = true;
        }
        if (media.Started) attempt.HasPlayed = _hasPlayed = true;
        if (media.Started && !_filmBegan)
        {
            _filmBegan = true;
            _face?.Tell(PlayerNews.FilmBegan);
        }
        if (media.Started && media.IsForwardOnly) TrackProgressiveIdle(attempt, media, state);
        _state = !media.Opened || !media.Started ? "loading" : state switch
        {
            MediaPlaybackState.Playing => "playing",
            MediaPlaybackState.Paused => "paused",
            MediaPlaybackState.Buffering => "buffering",
            _ => "loading",
        };
        SetLoading(_state is "loading" or "buffering");
        SetDisplayActive(_state != "paused");
        // Playing vs paused/buffering changes how the subtitle overlay extrapolates its clock.
        PushSubtitleClock();
        // Stall detection sees every state change, not only the 100 ms tick.
        UpdateBufferingSignals(attempt);
    }

    /// <summary>
    /// The mount started past the media's end (silo-server 4bee8f8): a transcode's playlist lists segments to the file's
    /// stored duration, and Silo answers those past the media's real end with no media, so this mount's HLS segments from
    /// its start to the playlist's end held none (a seek or start into that tail) and FFmpeg has nothing to open or play.
    /// The title ended there, as the web's hls.js steps over such segments to the end: end as the film's own end does (Up Next or
    /// back), never an error screen, a replan or a wait for the start budget. Playing into the tail ends normally anyway.
    /// </summary>
    private void EndAtEmptyTail(Attempt attempt, Mount media)
    {
        if (!IsCurrent(attempt, media) || media.FailureQueued || media.Started) return;
        // Finished: no failure, start budget or seek watchdog acts on this mount any more.
        media.FailureQueued = true;
        media.Opening.TrySetResult(false);
        Log.Info("player: HLS mount opened past the media's end (no media to the playlist's end); ending playback");
        _ = DispatchAsync(() =>
        {
            if (!_active || _leaving || _suspended || !ReferenceEquals(_attempt, attempt) || !ReferenceEquals(attempt.Media, media)) return;
            SetLoading(false);
            EndFilm();
        });
    }

    private void TrackProgressiveIdle(Attempt attempt, Mount media, MediaPlaybackState state)
    {
        var now = Environment.TickCount64;
        if (state == MediaPlaybackState.Paused)
        {
            media.PausedAt ??= now;
            return;
        }
        if (state != MediaPlaybackState.Playing) return;
        var pausedAt = media.PausedAt;
        media.PausedAt = null;
        // VideoPlayer.tsx PROGRESSIVE_REMUX_IDLE_REOPEN_MS: the server may have reaped the paused
        // response; playing again after a minute reopens it at the paused position.
        if (PlaybackProgressive.ShouldReopenAfterIdle(attempt.Plan, pausedAt, now))
            QueueProgressiveReconnect(attempt, media, "idle");
    }

    private void QueueProgressiveReconnect(Attempt attempt, Mount media, string reason)
    {
        if (!IsCurrent(attempt, media) || media.FailureQueued || media.Reconnecting) return;
        // A connection that recovered and played for a while starts a fresh reconnect budget.
        var now = Environment.TickCount64;
        if (now - attempt.ProgressiveReconnectAt > ProgressiveReconnectWindowMs) attempt.ProgressiveReconnects = 0;
        // Protocol §6.2: a transport that never showed a frame stays on the ordinary failure path.
        if (!media.Started || !attempt.ServerFeatures.Contains(PlaybackSeekReanchor.Feature)
            || attempt.ProgressiveReconnects >= MaxProgressiveReconnects)
        {
            QueueFailure(attempt, media, 0, isDecoder: false, isNetwork: true);
            return;
        }
        attempt.ProgressiveReconnects++;
        attempt.ProgressiveReconnectAt = now;
        media.Reconnecting = true;
        _ = ReconnectProgressiveAsync(attempt, media, reason);
    }

    private const int MaxProgressiveReconnects = 3;
    private const long ProgressiveReconnectWindowMs = 120_000;

    private async Task ReconnectProgressiveAsync(Attempt attempt, Mount media, string reason)
    {
        await _lifecycle.WaitAsync();
        var fallBack = false;
        try
        {
            if (!IsCurrent(attempt, media) || media.FailureQueued) return;
            // Each reason is a stream that ran dry while the viewer was playing, or an idle
            // reopen requested by Play: the replacement plays (protocol §6.2 step 4).
            var source = SourcePosition(attempt);
            Log.Info($"player: progressive reconnect reason={reason} count={attempt.ProgressiveReconnects}");
            // The same seek_reanchor the seek path uses: same route, session and tracks, no failure budget.
            // HLS through FFmpeg remounts the same plan locally; a progressive remux needs the server.
            var replacement = media.Transport.IsHls
                ? await RemountHlsAsync(attempt, new PlaybackSeek(source), paused: false)
                : await ReanchorSeekAsync(attempt, media, source, paused: false);
            fallBack = replacement is null;
            if (replacement is not null) PostPosition(attempt, SourcePosition(attempt), false);
        }
        catch (OperationCanceledException) when (attempt.Cancellation.IsCancellationRequested) { }
        catch (Exception ex)
        {
            LogFailure("progressive reconnect", ex);
            fallBack = true;
        }
        finally
        {
            media.Reconnecting = false;
            _lifecycle.Release();
            PushSubtitleClock(force: true);
        }
        // Refused, unreachable or a replacement that did not open: the ordinary failure path
        // decides for whichever mount is current (one replan without progressive, then the error).
        if (fallBack && attempt.Media is { } current && IsCurrent(attempt, current))
            QueueFailure(attempt, current, 0, isDecoder: false, isNetwork: true);
    }
}
