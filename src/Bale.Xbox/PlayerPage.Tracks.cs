using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media.Playback;

namespace Bale.Xbox;

/// <summary>
/// Mid-playback audio and subtitle picks (TvPlayerViewModel.kt selectAudioOption / selectSubtitleOption):
/// the Detail page's track lists for the playing file, and a track_change replan of the same session at
/// the current position, remounted like a seek reanchor. A refused change keeps the current playback.
/// A pick becomes the series' or movie's track preference once a plan plays it (PlaybackAttempt.PickTrack).
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>What plays now, as a Detail selection of the playing file: the plan's tracks.</summary>
    private PlaybackSelection? PlayingSelection()
    {
        if (_attempt is not { Plan: { } plan } attempt) return null;
        var audio = plan.SelectedTracks?.Audio?.Index ?? attempt.Play?.Asked.AudioTrackIndex;
        var subtitle = plan.SelectedTracks?.Subtitle?.Index ?? attempt.Play?.Asked.SubtitleTrackIndex ?? -1;
        return new PlaybackSelection(attempt.PlayingFileId, audio is { } a ? checked((int)a) : null, checked((int)subtitle));
    }

    /// <param name="remember">
    /// False for a step of another pick rather than the viewer's own choice (closed captions turning a server subtitle off
    /// first): no preference waits for the plan it brings.
    /// </param>
    private async Task ChangeTracksAsync(int? audioIndex, int? subtitleIndex, bool remember = true)
    {
        // Never queue behind an open, replan or seek; the viewer can pick again.
        if (!_lifecycle.Wait(0))
        {
            Log.Info("player: track change busy");
            return;
        }
        _seeking = true;
        _remounting = true;
        // A seek made while the change is in flight is kept for the stream it brings (PlayerPage.Seek.cs, TakeReplanSeek).
        BeginReplanSeeks();
        PlayerTrackPick? pick = null;
        var pickedIn = _attempt;
        // Once a plan is adopted the pick waits for a plan that plays it; before that, a change that ends is refused.
        var adopted = false;
        // A local audio switch is reported to the server once it has settled, after this change releases the player.
        (Attempt Attempt, Mount Media, int Index)? reportAudio = null;
        try
        {
            if (_attempt is not { Media: { Opened: true, FailureQueued: false, Player: { } player } media } attempt
                || !IsCurrent(attempt, media)) return;
#if DEBUG_SERVER
            if (attempt.DebugUrl is not null) return;
#endif
            pick = !remember ? null
                : audioIndex is { } audio ? attempt.Play!.PickTrack(PlayerTrackKind.Audio, audio)
                : subtitleIndex is { } subtitle ? attempt.Play!.PickTrack(PlayerTrackKind.Subtitle, subtitle) : null;
            // TvPlayerViewModel.kt rememberSeriesSubtitleChoice / confirmDesiredAudio: a pick of what already plays has
            // nothing to switch or commit and is saved at once.
            if (pick is { IsPlaying: true })
            {
                adopted = true;
                SaveTrackPicks(attempt);
                return;
            }
            // Held under the lifecycle gate: no other pick, replan or seek runs while the feed switch is off the UI thread.
            switch (await TrySwitchAudioLocallyAsync(attempt, media, audioIndex, subtitleIndex))
            {
                case true:
                    adopted = true;
                    // A Dolby reopen (ReopenOnAudioAsync) reports on the mount it opened.
                    reportAudio = (attempt, attempt.Media ?? media, audioIndex!.Value);
                    return;
                case null:
                    // The attempt or mount changed during the feed: nothing switched, the pick is refused below.
                    return;
            }
            var paused = player.PlaybackSession.PlaybackState == MediaPlaybackState.Paused;
            // silo-server 4a73f48/d22e55f: a seek still waiting, not the clock it has not moved yet.
            var position = ReplanSeekPosition(attempt);
            // After a lowering, a track change keeps asking for it (the kept step-down estimate, no source).
            var kept = ClientBufferingReplan("track_change");
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(attempt.Cancellation.Token);
            deadline.CancelAfter(TimeSpan.FromSeconds(15));
            var answer = await attempt.Play!.AskForTracksAsync(position, audioIndex, subtitleIndex, kept, deadline.Token);
            var decision = answer.Decision;
            // Outcome is a server enum code; never log the plan or its URL.
            Log.Info($"player: track change outcome={decision.Outcome} audio={audioIndex?.ToString() ?? "-"} subtitle={subtitleIndex?.ToString() ?? "-"}");
            if (!IsCurrent(attempt, media)) return;
            if (!PlaybackMessages.ValidatePlayable(decision).IsPlayable || decision.SessionId != attempt.SessionId)
            {
                Log.Info("player: track change refused; playback continues unchanged");
                return;
            }

            if (TryAdoptSubtitleInPlace(attempt, media, answer, audioIndex))
            {
                adopted = true;
                return;
            }
            // Saved when the replacement opens, if the answer plays the pick (OnMediaOpened, SaveTrackPicks).
            adopted = true;
#if DEBUG_SERVER
            _debugTrackOutcome = "replanned";
#endif
            await RemountOnTracksAnswerAsync(attempt, answer, kept, position, paused);
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        {
            // A server end leaves the player (PlayerPage.ServerEnd.cs); any other failure keeps playback unchanged.
            if (_attempt is not { } current || !LeftForServerEnd(current, ex)
                && !RenewedLostSession(current, ex, PlaybackSessionLossSource.Replan)) LogFailure("track change", ex);
        }
        finally
        {
            // A refused, failed or abandoned change never makes its pick the viewer's choice; a newer pick waits on.
            if (pick is not null && !adopted) pickedIn?.Play?.RefuseTrack(pick);
            _seeking = false;
            _remounting = false;
            _lifecycle.Release();
            // After the release: a seek the replacement did not take runs on whatever plays now.
            EndReplanSeeks();
            // In the finally: the local switch returns from inside the try.
            if (reportAudio is { } report) _ = ReportLocalAudioAsync(report.Attempt, report.Media, report.Index);
        }
    }

    /// <summary>
    /// TvPlayerViewModel.kt selectAudioOption: a direct play of the original already carries every audio track, so
    /// an audio pick selects it on the player (no remount, no rebuffer; the server only hears of it afterwards, ReportLocalAudioAsync). False when the pick needs the
    /// server: a subtitle change, a remux/transcode, or a track the mount cannot map, which then replans as before.
    /// Null when the attempt or mount changed while the wrapper's feed switch ran off the UI thread (nothing switched).
    /// Returns on the UI thread.
    /// </summary>
    private async Task<bool?> TrySwitchAudioLocallyAsync(Attempt attempt, Mount media, int? audioIndex, int? subtitleIndex)
    {
        if (subtitleIndex is not null || audioIndex is not { } index || media.Player is null
            || attempt.Play?.SwitchesAudioItself(index) != true) return false;
        OriginalAudioSwitch result;
        try
        {
            // Same-format picks feed the playing stream (wrapper bale.100); others take the normal MF switch.
            result = await SwitchOriginalAudioAsync(attempt, media, index);
            if (result.Kind == OriginalAudioSwitchKind.Dropped) return null;
        }
        catch (PlaybackAudioSelectionException)
        {
            Log.Info("player: local audio switch unavailable; replanning");
            return false;
        }
        if (result.Kind == OriginalAudioSwitchKind.Reopen)
        {
            await ReopenOnAudioAsync(attempt, index, result.From);
            return true;
        }
        // The decoder flushes and refills: that wait is the switch's, never a network stall (BufferingSignals).
        _bufferingSignals.NoteLocalTrackSwitch(Environment.TickCount64);
        attempt.Play.SwitchedAudio(index);
        TellPlan(attempt);
        Log.Info($"player: audio switched locally audio={index}");
        // TvPlayerViewModel.kt confirmDesiredAudio: the player is on the picked track, so now it is the viewer's choice.
        SaveTrackPicks(attempt);
        ShowTracks();
#if DEBUG_SERVER
        RefreshStats(attempt);
        _debugTrackOutcome = result.IsFed ? "feed" : "local";
#endif
        return true;
    }

    private enum OriginalAudioSwitchKind { Dropped, Switched, Reopen }

    /// <param name="From">On a reopen, the film's own number of the track that played before the pick.</param>
    /// <param name="IsFed">The wrapper feeds the track into the stream that Media Foundation plays already.</param>
    private readonly record struct OriginalAudioSwitch(OriginalAudioSwitchKind Kind, int? From = null, bool IsFed = false);

    /// <summary>
    /// Has the film play the track with this place in the catalog: fed into the stream that plays where the wrapper can (bale.100),
    /// else by Media Foundation's own switch (native/bale-native/src/film/sound.rs). Dropped when the attempt or mount changed
    /// meanwhile. Reopen when the pick goes into Dolby on the system Dolby decoder (PlaybackDolbyReopen): nothing is switched,
    /// the caller remounts the plan on the picked track. Throws PlaybackAudioSelectionException.
    /// </summary>
    private async Task<OriginalAudioSwitch> SwitchOriginalAudioAsync(Attempt attempt, Mount media, int planIndex)
    {
        FilmNews answer;
        try { answer = await media.Backend.ChooseAudioAsync(planIndex, media.Token); }
        // ChangeTracksAsync holds the lifecycle gate across this await, so no newer pick, replan or seek ran meanwhile; a
        // changed attempt or mount (left, failed, remounted) drops the result.
        catch (OperationCanceledException) { return new(OriginalAudioSwitchKind.Dropped); }
        if (!IsCurrent(attempt, media) || media.FailureQueued) return new(OriginalAudioSwitchKind.Dropped);
        return answer.Kind switch
        {
            FilmNewsKind.AudioPlays => new(OriginalAudioSwitchKind.Switched, IsFed: answer.IsFed),
            FilmNewsKind.AudioReopens => new(OriginalAudioSwitchKind.Reopen, answer.PlayedBefore),
            _ => throw new PlaybackAudioSelectionException(answer.Failure?.IsDecoder == true),
        };
    }

    /// <summary>
    /// A pick into Dolby on the system Dolby decoder (PlaybackDolbyReopen): the MF switch would loop on pause and restart,
    /// so the same plan is remounted locally (no server replan) at the current position, opening on the picked track, in
    /// the same paused or playing state. Keeps Dolby passthrough (Atmos). Called under the pick's lifecycle gate; the
    /// caller saves nothing more: the pick is saved here and reported to the server afterwards (ReportLocalAudioAsync).
    /// </summary>
    private async Task ReopenOnAudioAsync(Attempt attempt, int audioIndex, int? from)
    {
        Log.Info($"player: audio switch into Dolby reopens at position from={from?.ToString() ?? "-"} to={audioIndex}");
        var started = Environment.TickCount64;
        var paused = attempt.Media?.Player?.PlaybackSession.PlaybackState == MediaPlaybackState.Paused;
        var position = ReplanSeekPosition(attempt);
        Pause(attempt);
        DisposeSubtitles();
        DisposeMount(attempt);
        // The play now names the picked track, so the new mount opens on it (film/sound.rs).
        attempt.Play!.SwitchedAudio(audioIndex);
        TellPlan(attempt);
        SaveTrackPicks(attempt);
#if DEBUG_SERVER
        _debugTrackOutcome = "reopened";
#endif
        var resume = TakeReplanSeek(attempt.Plan!, position);
        attempt.Position = _sourcePosition = PlaybackProgressive.MountSourceStart(attempt.Plan!, resume);
        _state = "loading";
        SetLoading(true);
        var timeline = PlaybackTimeline.From(attempt.Plan!.Timeline);
        await MountPlanAsync(attempt, PlaybackProgressive.MountPlayerStart(attempt.Plan,
            timeline.PlayerForSource(resume) ?? timeline.PlayerStartSeconds), paused);
        if (await OpenedReplacementAsync(attempt) is not null)
            Log.Info($"player: audio reopen opened ms={Environment.TickCount64 - started}");
        ShowTracks();
    }

    /// <summary>
    /// silo-apple PlayerViewModel.selectAudio: on the v3 path the server owns every audio pick. A local switch already
    /// plays the track, so the same track_change replan only tells the session which track (and codec) plays now, with no
    /// connection limit (replan_body.rs, only_report). An answer that keeps the stream (<see cref="PlaybackNewPlan.Change"/>)
    /// is adopted in place; one that changes it is already what the server serves and is mounted. A refusal or failure
    /// leaves the local switch as it is and never touches playback.
    /// Sent only once playback has moved on (3 s of play, up to 20 s), outside the pick's gate and seek flags, so it never runs into
    /// Media Foundation's restart after a declined (format-changing) switch. Takes the gate without waiting (busy = another
    /// change runs and carries the track itself); a seek made meanwhile waits for it (BeginReplanSeeks), never _seeking.
    /// </summary>
    private async Task ReportLocalAudioAsync(Attempt attempt, Mount media, int audioIndex)
    {
        try
        {
            // Settled = the clock moved three seconds past where the switch left it: right after a declined switch the engine
            // still reads Playing before Media Foundation's restart begins (2026-12-08), so the state alone is too early.
            double? from = null;
            for (var waited = 0; ; waited += 250)
            {
                if (!IsCurrent(attempt, media) || media.Player is not { } player) return;
                var session = player.PlaybackSession;
                from ??= session.Position.TotalSeconds;
                if (session.PlaybackState == MediaPlaybackState.Playing && session.Position.TotalSeconds >= from + 3
                    || session.PlaybackState == MediaPlaybackState.Paused && waited >= 3000) break;
                if (waited >= 20_000)
                {
                    Log.Info("player: audio report skipped; the player did not settle");
                    return;
                }
                await Task.Delay(250, attempt.Cancellation.Token);
            }
        }
        catch (OperationCanceledException) { return; }
        if (attempt.Play?.Asked.AudioTrackIndex != audioIndex) return;
        if (!_lifecycle.Wait(0))
        {
            Log.Info("player: audio report skipped; the player is busy");
            return;
        }
        BeginReplanSeeks();
        try
        {
            if (!IsCurrent(attempt, media)) return;
            var position = ReplanSeekPosition(attempt);
            var kept = ClientBufferingReplan("track_change");
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(attempt.Cancellation.Token);
            deadline.CancelAfter(TimeSpan.FromSeconds(5));
            var answer = await attempt.Play.ReportAudioAsync(position, audioIndex, kept, deadline.Token);
            var decision = answer.Decision;
            if (!IsCurrent(attempt, media)) return;
            if (!PlaybackMessages.ValidatePlayable(decision).IsPlayable || decision.SessionId != attempt.SessionId
                || decision.PlaybackPlan is not { } plan)
            {
                Log.Info($"player: audio report outcome={decision.Outcome} refused; the local switch stays");
                return;
            }
            // Fixed names and the server's reason code, never other values.
            if (answer.Change is { } change)
            {
                Log.Info($"player: audio report answer changes {change} delivery={plan.Delivery} reason={plan.DecisionReason}; remounting");
                await RemountOnAudioReportAsync(attempt, media, answer);
                return;
            }
            TakePlan(attempt, answer);
            Log.Info($"player: audio switch reported audio={audioIndex}");
            ShowTracks();
#if DEBUG_SERVER
            RefreshStats(attempt);
#endif
        }
        catch (OperationCanceledException) { Log.Info("player: audio report timed out; the local switch stays"); }
        catch (Exception ex)
        {
            // A server end leaves the player (PlayerPage.ServerEnd.cs); any other failure keeps the local switch.
            if (_attempt is not { } current || !LeftForServerEnd(current, ex)
                && !RenewedLostSession(current, ex, PlaybackSessionLossSource.Replan)) LogFailure("audio report", ex);
        }
        finally
        {
            _lifecycle.Release();
            EndReplanSeeks();
        }
    }

    /// <summary>
    /// Mounts a track_change answer in place of the playing stream, at <paramref name="position"/> or the viewer's newer seek.
    /// Call under the lifecycle gate with the seek and remount flags set.
    /// </summary>
    /// <param name="kept">The quality that the request kept. An audio report asks for none.</param>
    private async Task RemountOnTracksAnswerAsync(Attempt attempt, PlaybackNewPlan answer, BufferingQualityReplan? kept, double position, bool paused)
    {
        Pause(attempt);
        DisposeSubtitles();
        DisposeMount(attempt);
        TakePlan(attempt, answer);
        var plan = attempt.Plan!;
        // The viewer's newest seek made while the replan was in flight, when the new plan can start there.
        var resume = TakeReplanSeek(plan, position);
        attempt.Position = _sourcePosition = PlaybackProgressive.MountSourceStart(plan, resume);
        AdoptBufferingPlan(attempt, controllerInitiated: false, kept?.BandwidthEstimateKbps);
        _state = "loading";
        SetLoading(true);
        var timeline = PlaybackTimeline.From(plan.Timeline);
        await MountPlanAsync(attempt, PlaybackProgressive.MountPlayerStart(plan,
            timeline.PlayerForSource(resume) ?? timeline.PlayerStartSeconds), paused);
        await OpenedReplacementAsync(attempt);
        ShowTracks();
    }

    /// <summary>
    /// An audio report's answer that changes the stream: the server has already committed it and stops serving the one that
    /// plays, so it is mounted (silo-server playback_v3.go ApplyReplacement).
    /// </summary>
    private async Task RemountOnAudioReportAsync(Attempt attempt, Mount media, PlaybackNewPlan answer)
    {
        _seeking = true;
        _remounting = true;
        try
        {
            var paused = media.Player?.PlaybackSession.PlaybackState == MediaPlaybackState.Paused;
            await RemountOnTracksAnswerAsync(attempt, answer, kept: null, ReplanSeekPosition(attempt), paused);
        }
        finally
        {
            _seeking = false;
            _remounting = false;
        }
    }

    /// <summary>
    /// A subtitle pick whose replan answer keeps the playing stream (<see cref="PlaybackNewPlan.Change"/>): adopt the
    /// answer and swap only Bale's overlay; the video keeps playing (InPlacePlanAdoption.kt / silo-apple's
    /// report replan). An embedded image track the FFmpeg sink must draw is bound when the mount opens, so such
    /// an answer still remounts.
    /// </summary>
    private bool TryAdoptSubtitleInPlace(Attempt attempt, Mount media, PlaybackNewPlan answer, int? audioIndex)
    {
        if (audioIndex is not null || answer.Decision.PlaybackPlan is null) return false;
        if (answer.Change is { } change)
        {
            // A fixed field name, never a value.
            Log.Info("player: subtitle answer changes " + change + "; remounting");
            return false;
        }
        // The FFmpeg source learned at its opening whose pictures to hand over.
        if (answer.SubtitleOpensSource) return false;
        TakePlan(attempt, answer);
        ChangeSubtitle(attempt, media);
        Log.Info("player: subtitle switched in place");
        SaveTrackPicks(attempt);
        ShowTracks();
        return true;
    }

    /// <summary>
    /// A plan now plays (a mount opened, a subtitle answer was adopted in place, or the original switched audio locally):
    /// the waiting picks it plays become the series' or movie's track preference, and the Detail
    /// page underneath reads its choices again on return (PagesWindow.TracksSaved). Never fails playback.
    /// </summary>
    private void SaveTrackPicks(Attempt attempt)
    {
        try
        {
            foreach (var played in attempt.Play?.TakePlayedTracks(attempt.Request.Detail) ?? Array.Empty<PlayerTrackPlayed>())
            {
                // Fixed words only, never a track's name or language.
                var kind = played.Kind == PlayerTrackKind.Audio ? "audio" : "subtitle";
                if (played.Write is not { } write)
                {
                    Log.Info($"player: {kind} pick plays; no series, movie or catalog track to remember it for");
                    continue;
                }
                PagesWindow.TracksSaved(write);
                _ = SaveTrackPreferenceAsync(attempt.Client.Detail, write, kind);
            }
        }
        catch (Exception ex) { LogFailure("track preference", ex); }
    }

    /// <summary>
    /// Not on the attempt's token: the write outlives the player (silo-roku 3ae62aa TRACK_PREFS_OWNER), so Back right after
    /// a pick does not cancel it. A failure costs the remembered track, never playback.
    /// </summary>
    private static async Task SaveTrackPreferenceAsync(DetailFeed feed, PlayerTrackPreferenceWrite write, string kind)
    {
        try
        {
            await feed.SaveTrackPreferenceAsync(write);
            Log.Info($"player: {kind} preference saved");
        }
        catch (Exception ex) { LogFailure(kind + " preference", ex); }
    }
}
