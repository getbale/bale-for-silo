using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// Opens a film for the plan of the attempt: HDMI first, then the reader and everything after it, which the film does by itself
/// (native/bale-native/src/film). What happens to it once it has its picture is in PlayerPage.FilmNews.cs.
/// </summary>
public sealed partial class PlayerPage
{
    private async Task MountPlanAsync(Attempt attempt, double playerStart, bool paused = false, bool rangeRefused = false)
    {
        // Every accepted plan mounts here: the start, the failure replan and each seek reanchor.
        await _room;
        attempt.Cancellation.Token.ThrowIfCancellationRequested();
        // The line carries protocol ids only (PlaybackPlanLog), never the URL or warning text.
        Log.Info("player: " + PlaybackPlanLog.Describe(attempt.Plan));
        // The mount this one replaces closes on the thread pool (DisposeMount); open after its decoders are gone.
        await WaitForMountCloseAsync("mount");
#if DEBUG_SERVER
        DebugDecoderLog.Reset();
        // Probe on this mount and keep its one range reader; the start budget also bounds the probe.
        Mount? debugMedia = attempt.DebugUrl is not null ? await ProbeDebugUrlAsync(attempt, playerStart, paused) : null;
#endif
        // Client-managed originals keep SDR HDMI; all other mounts retain native HDR policy.
        var sdrOutput = !attempt.Play!.Asked.HasHdrOutput;
        var consoleToneMap = ConsoleToneMapPolicy.RequiresToneMap(attempt.Plan!, sdrOutput, attempt.Request.Detail.Files,
            attempt.HlsThroughFfmpeg);
#if DEBUG_SERVER
        if (attempt.PretendHdr)
        {
            // Microsoft hevc-xbox: HDR10 can be tone-mapped by the media pipeline in SDR mode.
            // This explicit comparison never requests PQ or replans for an unavailable HDR mode.
            Log.Info("player: HDR output: " + DebugHdrPlayback.Output(true, attempt.Plan));
        }
        else
#endif
        if (!consoleToneMap && DisplayHdrPolicy.RequiresHdr10(attempt.Plan!))
        {
#if DEBUG_SERVER
            var hdrEnabled = attempt.MatchContentFrameRate
                ? await _hdrOutput.TryMatchContentAsync(attempt.Plan!)
                : await _hdrOutput.TryEnableHdr10Async();
            if (!hdrEnabled)
#else
            if (!await _hdrOutput.TryEnableHdr10Async())
#endif
            {
                attempt.Cancellation.Token.ThrowIfCancellationRequested();
                await RecoverCoreAsync(attempt, 0, isDecoder: false, isNetwork: false, hdrOutputFailed: true);
                return;
            }
        }
#if DEBUG_SERVER
        else if (attempt.MatchContentFrameRate) await _hdrOutput.TryMatchContentAsync(attempt.Plan!);
#endif
        else await _hdrOutput.RestoreAsync();
        // Back/suspend may arrive during the HDMI handshake. Do not open or start that mount.
        attempt.Cancellation.Token.ThrowIfCancellationRequested();
        // A kept overlay (seek reanchor) must not show the previous mount's track over this one;
        // StartSubtitles below reloads this plan's track for the new mount.
        _subtitles.Clear();
#if DEBUG_SERVER
        var media = debugMedia ?? NewMount(attempt, playerStart, paused);
#else
        var media = NewMount(attempt, playerStart, paused);
#endif
        media.Opens = media.Film.Ask(FilmQuestion(attempt, media.Transport, playerStart, paused), attempt.Request.Detail.Files);
        media.Route = media.Opens.Route;
#if DEBUG_SERVER
        DebugValidateUrlRoute(attempt, media);
#endif
        // From here the mount opens; the start budget may stop it (PlayerPage.StartBudget.cs) until this returns.
        try { await OpenMountAsync(attempt, media, playerStart, paused, rangeRefused); }
        finally { media.Mounting = false; }
    }

    /// <summary>The attempt's next mount, whose film may be on its way already (PlayerPage.EarlyFilm.cs).</summary>
    private Mount NewMount(Attempt attempt, double playerStart, bool paused)
    {
        var early = TakeEarlyFilm(attempt, playerStart);
        return attempt.Media = new(early?.Transport ?? attempt.Client.Playback.OpenMedia(attempt.Plan!), early?.Backend ?? NewFilm(),
            attempt.Cancellation.Token)
        {
            IsReading = early is not null,
            Start = StartWindow(attempt, playerStart),
            StartPaused = paused,
            StartBudget = NewStartBudget(),
#if DEBUG_SERVER
            DebugHang = DebugStartBudget.TakeHang(),
#endif
        };
    }

    /// <summary>Opens a new mount's film (MountPlanAsync's second half), and does what follows if it doesn't.</summary>
    private async Task OpenMountAsync(Attempt attempt, Mount media, double playerStart, bool paused, bool rangeRefused)
    {
        if (media.Opens.Refused is { } refused) throw new InvalidDataException(refused);
        _delivery = media.Transport.Delivery;
        _duration = media.Transport.DurationSeconds;
        StartSubtitles(attempt, media);
#if DEBUG_SERVER
        ResetStats(attempt);
#endif
        // Delivery is a protocol identifier, never a URL or server-supplied diagnostic string.
        var delivery = _delivery is { Length: > 0 and < 80 } value
            && value.All(c => char.IsAsciiLetterOrDigit(c) || c == '_') ? value : "unknown";
        Log.Info($"player: playable delivery={delivery}");
#if DEBUG_SERVER
        // bale-debug.sh start-budget hang=open: this mount's open never returns, as a source that never answers.
        if (media.DebugHang == "open") await DebugStartBudget.HangAsync(media.Token);
#endif
        try
        {
            // Back, a suspension and the start budget cancel the mount, and the film then ends the reads it waits for.
            using var interrupts = media.Token.UnsafeRegister(static film => ((Film)film!).Interrupt(), media.Film);
            await OpenReaderAsync(attempt, media, playerStart);
            await OpenPictureAsync(attempt, media);
        }
        catch (FilmFailedException failure)
        {
            media.Token.ThrowIfCancellationRequested();
            // Another mount took this one's place while it opened: nothing of it counts any more.
            if (!ReferenceEquals(attempt.Media, media)) return;
            switch (failure.Kind)
            {
                case FilmFailure.RangeRefused when !rangeRefused && attempt.ServerFeatures.Contains(PlaybackSeekReanchor.Feature):
                    await RemountRefusedRangeAsync(attempt, media, paused, failure);
                    break;
#if DEBUG_SERVER
                case FilmFailure.PacketsRefused:
                    LogFailure("FFmpeg open of the packet source", failure);
                    attempt.PacketSourceRefused = true;
                    DisposeMount(attempt);
                    await MountPlanAsync(attempt, playerStart, paused, rangeRefused);
                    break;
#endif
                default:
                    MountFailed(attempt, media, failure);
                    break;
            }
        }
    }

    /// <summary>Waits until the film's bytes can be read.</summary>
    private static async Task OpenReaderAsync(Attempt attempt, Mount media, double playerStart)
    {
        if (!media.IsReading)
        {
            var start = FilmStartAt(attempt, playerStart);
#if DEBUG_SERVER
            start = await ThroughPacketSourceAsync(attempt, media, start);
#endif
            media.IsReading = true;
            media.Film.Read(attempt.Play!, start);
        }
        var startsAt = await media.Backend.ReaderOpened.WaitAsync(media.Token);
        // An HLS film's clock reads 0 at the start of the segment that holds the place.
        if (media.Transport.IsHls) media.Transport.StartPlayerClockAt(startsAt);
        media.Token.ThrowIfCancellationRequested();
    }

    /// <summary>Opens everything after the reader, and waits until the page has heard that the film has its picture.</summary>
    private async Task OpenPictureAsync(Attempt attempt, Mount media)
    {
        var source = media.Opens.Source;
#if DEBUG_SERVER
        if (source?.Rav1g == true) DebugRav1gLog.Reset();
        if (source is not null) DebugDescribeUrlRoute(attempt, media);
#endif
        // Debug captures only our safe Bale diagnostics; production keeps the native logger off.
        FfmpegLogging.Configure();
        // In-band closed captions (fork bale.84's packet tap, docs/closed-captions.md): an H.264, HEVC or MPEG-2 mount gets its
        // own decoder and token, drawn at once while CC is on. After the reader opened, so an HLS mount's clock already starts at
        // its first segment (StartPlayerClockAt), the captions' timing origin.
        var captions = StartCaptions(media);
        if (!media.IsForwardOnly) media.OpensAtStart = source?.OpensAtStart == true;
        var detail = attempt.Request.Detail;
        var request = new FilmRequest(PlaybackControlsText.Title(detail), detail.Type == "episode" ? detail.Title : null,
            media.SubtitleStreamIndex, media.SubtitleSinkToken, captions, media.Transport.Timeline.SourceForPlayer(0) ?? 0
#if DEBUG_SERVER
            , DebugTuning(attempt, source)
#endif
            );
        var picture = media.Picture = new FilmPicture(media.Film, VideoHost);
        media.Player = media.Backend;
        media.Player.IsForwardOnly = media.IsForwardOnly;
        media.Player.Smoothness = attempt.Smoothness;
        picture.Show((place, size) => media.Film.Open(request, place, size, attempt.Smoothness));
        await media.Backend.Opened.WaitAsync(media.Token);
#if DEBUG_SERVER
        if (media.DebugRefusal is { } refusal) throw refusal;
#endif
    }

#if DEBUG_SERVER
    /// <summary>What the attempt's debug switches ask of the film beside its opening (<see cref="FilmQuestion"/>).</summary>
    private static FilmTuning DebugTuning(Attempt attempt, FilmSourcePlan? source)
    {
        var tuning = attempt.FfmpegTuning;
        // Once per attempt the log has the settings.
        var isNew = !attempt.FfmpegTuningLogged && source is { Refused: null };
        attempt.FfmpegTuningLogged |= isNew;
        return new(attempt.DebugUrl is not null, !tuning.DolbyReopenOff, attempt.FrameLog, tuning.DecoderOverride, tuning.ToneMapOverride,
            tuning.ColorInfoOverride, isNew, tuning.Prefetch);
    }
#endif

    /// <summary>
    /// docs/playback-api.md: a 409 means "reopen the stream at its current position". Nothing has played from this mount, so that
    /// is the plan's own source start.
    /// </summary>
    private async Task RemountRefusedRangeAsync(Attempt attempt, Mount media, bool paused, FilmFailedException refused)
    {
        Log.Info("player: progressive range refused; reanchoring");
        var answer = await RequestReanchorAsync(attempt, PlaybackTimeline.From(attempt.Plan!.Timeline).SourceStartSeconds);
        // The start budget ran out (or Back) while the server answered: no replacement mount.
        media.Token.ThrowIfCancellationRequested();
        if (answer is null || !ReferenceEquals(attempt.Media, media)) throw refused;
        DisposeMount(attempt);
        var kept = ClientBufferingReplan("seek_reanchor")?.BandwidthEstimateKbps;
        TakePlan(attempt, answer);
        AdoptBufferingPlan(attempt, controllerInitiated: false, kept);
        await MountPlanAsync(attempt, 0, paused, rangeRefused: true);
    }

    /// <summary>
    /// A film that didn't open. What the media engine refuses is a failed mount like any other: neither the decoder's nor the
    /// network's fault, so the remounts and the one replan follow. What came before the engine is thrown, for the caller's own
    /// recovery.
    /// </summary>
    private void MountFailed(Attempt attempt, Mount media, FilmFailedException failure)
    {
        switch (failure.Kind)
        {
            case FilmFailure.EmptyTail:
                // Segments with no media to the playlist's end (an MPEG-TS stream of only PAT/PMT has no streams).
                if (media.Player is not null) LogFailure("FFmpeg open past the media's end", failure);
                EndAtEmptyTail(attempt, media);
                break;
            case FilmFailure.Engine:
                Log.Info("player: engine could not open this stream");
#if DEBUG_SERVER
                media.EngineRefused = true;
#endif
                QueueFailure(attempt, media, failure.HResult, isDecoder: false, isNetwork: false);
                break;
            default:
                var error = FilmError(failure);
                if (!failure.WasEngine) throw error;
                LogFailure("opened", error);
                QueueFailure(attempt, media, error.HResult, isDecoder: false, IsNetworkFailure(error),
                    error is PlaybackAudioSelectionException audio ? audio.Failure : null);
                break;
        }
    }

    /// <summary>The failure as the page's flows know it.</summary>
    private static Exception FilmError(FilmFailedException failure) => failure.Kind switch
    {
        FilmFailure.Unplayable => new InvalidDataException(failure.Message),
        FilmFailure.Audio => new PlaybackAudioSelectionException(failure.IsDecoder),
        _ => failure,
    };

    /// <summary>What the film's opening depends on. The display is read on the UI thread.</summary>
    private static FilmOpeningQuestion FilmQuestion(Attempt attempt, PlaybackMedia transport, double playerStart, bool paused)
    {
        var dolbyOutput = DolbyOutputProbe.LastAnswer;
        DolbyOutputProbe.Refresh();
        var asked = attempt.Play!.Asked;
        // The claims as they stand: a new plan may have withdrawn some of the software ones.
        var facts = new FilmAttemptFacts(attempt.FfmpegEnabled, attempt.ForceFfmpeg, attempt.HlsThroughFfmpeg,
            attempt.HardwareOnlyAbove1080p, asked.HasHdrOutput, attempt.HardwareDecode, asked.VideoDecode, attempt.SdrDownscaleDeclined,
            attempt.Av1Decoder, attempt.Rav1gRemounted, attempt.SdrWhiteNits);
        var console = new FilmConsoleFacts(FfmpegWrapperVersion.Value, ConsoleToneMapRuntime.IsAvailable,
            ConsoleToneMapRuntime.SupportsP010, ConsoleToneMapRuntime.SupportsDownscale, ConsoleToneMapRuntime.SupportsSdrDownscale,
            ConsoleToneMapRuntime.SupportsDitheredNv12, Rav1gLibrary.Usable, dolbyOutput);
        return new(attempt.Plan!, attempt.PlayingFileId, transport.IsHls, transport.IsProgressive, playerStart,
            attempt.ResumesAt == playerStart, paused, facts, DisplayHdrOutput.CurrentRawSize(), DisplayHdrOutput.CurrentBitsPerPixel(), console
#if DEBUG_SERVER
            , attempt.FfmpegTuning.WriteOverrides
#endif
            );
    }
}
