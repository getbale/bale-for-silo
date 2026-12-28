#if DEBUG_SERVER
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private string _debugUrlDiagnostics = "";

    private async Task StartDebugUrlAsync(Attempt attempt)
    {
        try
        {
            var url = attempt.DebugUrl!;
            // The attempt's claims as for Silo playback (av1-decoder, av1-claim and the other debug overrides applied).
            var capabilities = await DetectClaimsAsync(attempt);
            attempt.Cancellation.Token.ThrowIfCancellationRequested();
            attempt.HardwareDecode = capabilities.VideoDecode.Where(decode => decode.Hardware).ToArray();
            attempt.FileId = DebugPlayUrlRequest.FileId;
            attempt.Play = PlaybackAttempt.WithoutServer(DebugPlayUrlRequest.FileId, capabilities, url.Plan());
            TellPlan(attempt);
            attempt.Position = _sourcePosition = attempt.Request.OverridePosition ?? 0;
            // Attached means the local pipeline is active too; no reporter, journal, session id or Silo call exists.
            attempt.Attached = true;
            _debugUrlDiagnostics = $"Debug file: [redacted-url]; no Silo session; av1-claim={attempt.Av1ClaimMaxHeight}; server claim limits are not negotiated\n";
            Log.Info("player: debug file [redacted-url]; no Silo session; probing through the normal range reader");
            await MountPlanAsync(attempt, attempt.Position);
        }
        catch (Exception) when (attempt.Cancellation.IsCancellationRequested) { }
        catch (DebugPlayUrlException ex) { await DebugUrlFailedAsync(ex.Message, ex.HResult); }
        catch (Exception ex)
        {
            LogFailure("debug file open", ex);
            await DebugUrlFailedAsync(attempt.Media?.StartBudgetRanOut == true
                ? "playback start budget expired" : "file open or playback failed; no server recovery", ex.HResult);
        }
    }

    private async Task<Mount> ProbeDebugUrlAsync(Attempt attempt, double playerStart, bool paused)
    {
        var url = attempt.DebugUrl!;
        var media = attempt.Media = new Mount(PlaybackMedia.OpenDebugFile(url.Url, attempt.Plan!), NewFilm(),
            attempt.Cancellation.Token)
        {
            Start = StartWindow(attempt, playerStart), StartPaused = paused, StartBudget = NewStartBudget(),
            DebugHang = DebugStartBudget.TakeHang(), IsReading = true,
            Route = new(false, false, null, null, null, null, null),
        };
        // The film then opens on the same reader, with no second one or retained decoded frames.
        using var interrupts = media.Token.UnsafeRegister(static film => ((Film)film!).Interrupt(), media.Film);
        media.Film.ReadFile(url.Url.AbsoluteUri, attempt.Plan!, FilmStartAt(attempt, playerStart));
        await media.Backend.ReaderOpened.WaitAsync(media.Token);
        FfmpegLogging.Configure(); // Native libavformat logging must go through the same redacting filter.
        var probe = await Task.Run(() =>
        {
            using var file = media.Film.OpenFile();
            return DebugFileProbeReader.Read(file, media.Token);
        });
        media.Token.ThrowIfCancellationRequested();
        attempt.Request = attempt.Request with { Detail = url.Detail(probe) };
        attempt.Play = attempt.Play!.WithPlan(url.Plan(probe));
        _face?.DebugTakeTitle(attempt.Request.Detail);
        TellPlan(attempt);
        media.Transport = PlaybackMedia.OpenDebugFile(url.Url, attempt.Play.Plan);
        _debugUrlDiagnostics += "Debug file: " + probe.Describe() + "\n";
        Log.Info("player: debug file " + probe.Describe());
        return media;
    }

    private static void DebugValidateUrlRoute(Attempt attempt, Mount media)
    {
        if (attempt.DebugUrl is null) return;
        // No server can transcode a debug file: a codec past the console's hardware limits (e.g. 4K H.264 on a 1080p-only
        // H.264 decoder) that Bale doesn't software-decode cannot play here; say so instead of a generic open failure.
        // Release decodes H.264/HEVC/VP9 such files inside the route's bounded software fallback (phase A), through the
        // console stage where one applies (phase B); the debug software fallback (ffmpeg-tune swfallback=on or
        // decoder=software) decodes them past those bounds too.
        if (media.Route.SoftwareVideo && media.Route.VideoCodec is { } codec && !SoftwareDecodePolicy.VideoCodecs.Contains(codec)
            && !media.Route.SoftwareFallback && !attempt.FfmpegTuning.SoftwareFallbackAdmits(media.Route))
            throw new DebugPlayUrlException(!SoftwareDecodePolicy.SoftwareFallbackVideoCodecs.Contains(codec)
                ? $"{codec} at this size/rate exceeds the console's hardware decoder and Bale does not software-decode {codec}; no server here to transcode"
                : media.Route.ConsoleStage && !ConsoleToneMapPolicy.SoftwareStageWrapperSupported(FfmpegWrapperVersion.Value)
                    ? $"{codec} past the console's hardware decoder needs FFmpeg software, and this wrapper's console stage takes only d3d11va frames (bale.80+ takes software frames); no server here to tone-map"
                    : $"{codec} is past the console's hardware decoder and outside Bale's software envelope (the claimed envelopes; 4:2:2/4:4:4 up to 30 fps; frames above 1080p only through the stage's downscale; see docs/software-decode.md) (debug: ffmpeg-tune swfallback=on); no server here to transcode");
        // sub= hands the stream to the bitmap sink, which only the FFmpeg demuxer feeds; no route is forced.
        if (attempt.DebugUrl.SubtitleStream is not null && !media.Route.UseFfmpeg)
            throw new DebugPlayUrlException("sub= needs the FFmpeg route; this file takes the system route (debug: scripts/bale-debug.sh ffmpeg direct forces it)");
        if (media.Route.ConsoleToneMap && !media.Route.UseFfmpeg)
            throw new DebugPlayUrlException("tone map declined: FFmpeg is disabled or the codec is unsupported");
        if (media.Route.ConsoleStage && !ConsoleToneMapRuntime.IsAvailable)
            throw new DebugPlayUrlException("console stage declined: runtime is unavailable");
        // Software H.264 takes the stage too since wrapper bale.80 (phase B).
        if (media.Route.ConsoleToneMap && media.Route.VideoCodec is not ("hevc" or "vp9")
            && !(media.Route.VideoCodec == "h264" && media.Route.SoftwareVideo)
            && !(media.Route.VideoCodec == "av1" && attempt.Av1Decoder == "rav1g" && Rav1gLibrary.Usable))
            throw new DebugPlayUrlException(media.Route.VideoCodec == "av1" && attempt.Av1Decoder == "rav1g"
                ? $"tone map declined: AV1 needs rav1g ({Rav1gLibrary.Detail})"
                : "tone map declined: requires HEVC/VP9, software H.264 or rav1g AV1");
    }

    private void DebugDescribeUrlRoute(Attempt attempt, Mount media)
    {
        if (attempt.DebugUrl is null) return;
        var route = $"route={(media.Route.SoftwareVideo ? "software" : "system")} codec={media.Route.VideoCodec} stage={media.Route.ConsoleStage}";
        if (media.Route.SoftwareFallback)
            route += "; software fallback (past the hardware decoder, inside the release envelope"
                + (media.Route.ConsoleStage ? ", through the console stage)" : ")");
        else if (attempt.FfmpegTuning.SoftwareFallbackAdmits(media.Route))
            route += "; debug software fallback (past the release envelope; release builds refuse it)";
        if (media.Route.VideoCodec == "av1")
        {
            route += !attempt.FfmpegTuning.SoftwareVideo(media.Route.SoftwareVideo) ? "; rav1g not applied: ffmpeg-tune decoder override"
                : attempt.Av1Decoder != "rav1g" ? "; rav1g not selected (av1-decoder dav1d)"
                : !Rav1gLibrary.Usable ? $"; rav1g unavailable ({Rav1gLibrary.Detail}); dav1d"
                : media.Opens.Source?.Av1.Rav1g == true ? "; rav1g requested (no server fps/size claim gate)"
                : "; rav1g declined: route is not software AV1 or decoder was withdrawn";
        }
        _debugUrlDiagnostics += "Debug file: " + route + "\n";
        Log.Info("player: debug file " + route);
    }

    /// <summary>rav1g's answer for a debug file, which no server can give in another form. True: the film must not play.</summary>
    private bool DebugRefusesOpened(Attempt attempt, Mount media)
    {
        if (attempt.DebugUrl is null || !media.Rav1gRoute) return false;
        _debugUrlDiagnostics += $"Debug file: AV1 open used {(media.Rav1gActive ? "rav1g" : "dav1d; rav1g declined (see Bale rav1g log)")}\n";
        if (media.Rav1gActive || !media.Route.ConsoleToneMap) return false;
        media.DebugRefusal = new("rav1g declined; dav1d cannot provide this HDR stage");
        return true;
    }

    private async Task DebugUrlFailedAsync(string reason, int hresult)
    {
        // Only fixed local diagnostics or numeric FFmpeg/HRESULT values, never arbitrary transport exception prose.
        var message = $"Debug file: {reason}; hr=0x{unchecked((uint)hresult):X8}";
        if (_attempt is { DebugUrl: not null, Av1Decoder: "rav1g", Media: { Route.VideoCodec: "av1" } })
        {
            var (_, _, fallback, failed, _) = DebugRav1gLog.Snapshot();
            if (fallback is not null || failed is not null) message += $"; rav1g={failed ?? fallback}";
        }
        Log.Info("player: " + message);
        _debugNavigationFailure = ("409 Conflict", message + "\n");
        await ShowErrorAsync(message);
    }
}
#endif
