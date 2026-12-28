using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// What a film is opened with, asked of Rust (native/bale-core/src/film_opening) and made as the player made it before. The
/// answers for <see cref="FilmOpeningTestSupport.Films"/> are also recorded in native/bale-core/tests/fixtures/film-openings.json, which Rust's own
/// tests compare with.
/// </summary>
[Collection("Player seek")]
public sealed class RustPortFilmOpeningDifferentialTests : IDisposable
{
    private readonly string? _toneMapWords = Environment.GetEnvironmentVariable("BALE_TONEMAP_DEBUG");

    public void Dispose()
    {
        (ConsoleToneMapRuntime.IsAvailable, ConsoleToneMapRuntime.SupportsP010, ConsoleToneMapRuntime.SupportsDownscale) = (true, true, true);
        (ConsoleToneMapRuntime.SupportsSdrDownscale, ConsoleToneMapRuntime.SupportsDitheredNv12) = (true, true);
        ForgetSwitches();
        Environment.SetEnvironmentVariable("BALE_TONEMAP_DEBUG", _toneMapWords);
    }

    private static void ForgetSwitches()
    {
        (DebugToneMapSwitches.OutputWidth, DebugToneMapSwitches.OutputHeight) = (0, 0);
        DebugOutputDepthSwitch.TrySet("display");
        DebugEngineTargetSwitch.TrySet("auto");
        foreach (var key in Rav1gKeys.Keys) DebugRav1gTuning.TrySet(key, "default");
    }

    [Fact]
    public void EveryKindOfFilmOpensAsBefore()
    {
        var routes = new HashSet<string>();
        foreach (var film in Films)
        foreach (var situation in Situations)
        {
            var words = Compare(film.Name, situation(film.Plan), [film.File], tuning: null).RouteWords;
            Compare(film.Name + ", debug build", situation(film.Plan), [film.File], new());
            routes.Add(words);
        }
        // Each kind of route is among them.
        Assert.Equal(new[]
        {
            "Windows reader (direct)", "ffmpeg DV7 base layer", "ffmpeg d3d11va + console downscale", "ffmpeg d3d11va + console tone map",
            "ffmpeg software + console downscale", "ffmpeg software + console tone map", "ffmpeg software decode",
            "ffmpeg system decoder passthrough", "ffmpeg system decoder, DV8 base layer",
        }, routes.Order(StringComparer.Ordinal));
    }

    [Fact]
    public void AnyFactsAndOverridesOpenAsBefore()
    {
        var random = new Random(727);
        for (var run = 0; run < 6_000; run++)
        {
            var tuning = random.Next(3) == 0 ? null : RandomTuning(random);
            ForgetSwitches();
            RandomStage(random);
            if (tuning is not null) RandomSwitches(random);
            var film = Films[random.Next(Films.Count)];
            var usual = random.Next(4) != 0;
            var plan = usual ? film.Plan : RustPortDifferentialTests.Plan(random);
            FileVersion[] files = usual ? [film.File] : [RustPortDifferentialTests.Version(random), RustPortDifferentialTests.Version(random)];
            Compare($"run {run}, {film.Name}", RandomQuestion(random, plan, files), files, tuning);
        }
    }

    private static FilmOpening Compare(string name, FilmOpeningQuestion question, FileVersion[] versions, DebugFfmpegInputTuning? tuning)
    {
        var files = TitleTestSupport.Files(versions);
        var catalogAudio = versions.FirstOrDefault(file => file.FileId == question.FileId) is { } playing && question.FileId is not null
            ? playing.AudioTracks?.Count ?? 0 : (int?)null;
        var old = new FilmOpeningReference(question, files, catalogAudio, tuning).Open();
        var opening = (question with { Overrides = tuning is null ? null : tuning.WriteOverrides }).Ask(files);
        Assert.True(old.Route == opening.Route, $"{name}: {old.Route} became {opening.Route}");
        Assert.Equal((name, old.RouteWords, old.Window, old.Refused), (name, opening.RouteWords, opening.Window, opening.Refused));
        if (old.Refused is not null) return opening;
        Assert.Equal((name, old.Source is null), (name, opening.Source is null));
        if (old.Source is { } was) Compare(name, was, opening.Source!);
        if (old.EngineLines is null) return opening;
        Assert.Equal((name, old.EngineCode, Lines(old.EngineLines)), (name, opening.Engine.Code, Lines(opening.Engine.Lines)));
        return opening;
    }

    private static void Compare(string name, FilmOpeningReference.SourceResult old, FilmSourcePlan source)
    {
        Assert.Equal((name, old.DecoderLine, Lines(old.SettingsLines), old.Refused),
            (name, source.DecoderLine, Lines(source.SettingsLines), source.Refused));
        Assert.Equal((name, old.Av1, old.Rav1g, old.SoftwareVideo), (name, source.Av1, source.Rav1g, source.SoftwareVideo));
        if (old.Refused is not null) return;
        Assert.Equal(name + "\n" + Describe(old.Config!), name + "\n" + Describe(FilmSourceSettings.Config(source.Settings)));
        Assert.Equal((name, Lines(old.Lines!)), (name, Lines(source.Lines)));
        Assert.Equal((name, old.OpensAtStart, old.AudioSwitchInPlace, old.OwnDecoders, old.BufferMs, old.Guard),
            (name, source.OpensAtStart, source.AudioSwitchInPlace, source.OwnDecoders, source.BufferMs, source.Guard));
    }

    private static string Lines(string[] lines) => string.Join('\n', lines);

    /// <summary>Everything that Bale sets, the options in their order.</summary>
    private static string Describe(MediaSourceConfig config) => $"""
        decoder={config.Video.VideoDecoderMode} hdr={config.Video.HdrSupport} threads={config.Video.MaxDecoderThreads}
        aac={config.Audio.SystemDecoderAAC} mp3={config.Audio.SystemDecoderMP3} forced={config.Subtitles.AutoSelectForcedSubtitles}
        fast={config.General.FastSeek} extend={config.General.AutoExtendDuration} read={config.General.FileStreamReadSize}
        ahead={config.General.ReadAheadBufferEnabled} {config.General.ReadAheadBufferSize} {config.General.ReadAheadBufferDuration}
        {string.Join('\n', config.FFmpegOptions.Select(option => $"{option.Key}={option.Value}"))}
        """;

    // What they are opened on.

    private static readonly Func<PlaybackPlan, FilmOpeningQuestion>[] Situations =
    [
        plan => new(plan, "file", false, false, 0, false, false, Usual, (1920, 1080), 24, Package),
        plan => new(plan, "file", false, false, 1234.5674, true, false, Usual with { SdrWhiteNits = 203 }, (3840, 2160), 30, Package),
        plan => new(plan, "file", false, false, 600, false, true, Usual with { HasHdrOutput = true }, (3840, 2160), 36, Package with { DolbyOutput = 1 }),
        plan => new(plan, "file", false, false, 7, true, false, Usual with { Av1Decoder = "dav1d", ForceFfmpeg = true }, null, null,
            Package with { DolbyOutput = null }),
        plan => new(plan, "file", false, false, 90, false, false, Usual with { HardwareOnlyAbove1080p = true, Rav1gWithdrawn = true },
            (1920, 1080), 24, Package with { DolbyOutput = 2 }),
        plan => new(plan, "file", false, false, 0, false, false, Usual with { FfmpegEnabled = false }, (1920, 1080), 24, Package),
        plan => new(Delivered(plan, "server_remux_progressive"), "file", false, true, 300, false, false, Usual, (1920, 1080), 24, Package),
        plan => new(Delivered(plan, "server_remux_hls"), "file", true, false, 300, false, false, Usual, (1920, 1080), 24, Package),
    ];

    // Chance.

    private static T Pick<T>(Random random, params T[] values) => values[random.Next(values.Length)];

    private static bool Rarely(Random random) => random.Next(6) == 0;

    private static void RandomStage(Random random)
    {
        ConsoleToneMapRuntime.IsAvailable = !Rarely(random);
        ConsoleToneMapRuntime.SupportsP010 = !Rarely(random);
        ConsoleToneMapRuntime.SupportsDownscale = !Rarely(random);
        ConsoleToneMapRuntime.SupportsSdrDownscale = !Rarely(random);
        ConsoleToneMapRuntime.SupportsDitheredNv12 = !Rarely(random);
    }

    private static void RandomSwitches(Random random)
    {
        (DebugToneMapSwitches.OutputWidth, DebugToneMapSwitches.OutputHeight) = Rarely(random) ? (1280, 720) : (0, 0);
        DebugOutputDepthSwitch.TrySet(Rarely(random) ? "source" : "display");
        DebugEngineTargetSwitch.TrySet(Rarely(random) ? Pick(random, "bgra", "fp16", "rgb10") : "auto");
        foreach (var (key, values) in Rav1gKeys) DebugRav1gTuning.TrySet(key, Rarely(random) ? Pick(random, values) : "default");
        Environment.SetEnvironmentVariable("BALE_TONEMAP_DEBUG", Pick(random, null, "", "fixedpeak", "nostate,bilinearchroma", "fixedpeak,bilinearchroma"));
    }

    private static readonly Dictionary<string, string[]> Rav1gKeys = new()
    {
        ["inflight"] = ["1", "8"], ["perf"] = ["on", "off", "frames"], ["parse"] = ["1", "2"], ["outtex"] = ["0", "12"], ["images"] = ["4"],
        ["display"] = ["on", "off"], ["flush"] = ["on", "off"],
    };

    private static FilmOpeningQuestion RandomQuestion(Random random, PlaybackPlan plan, FileVersion[] files)
    {
        var stream = random.Next(8);
        var claims = Device.VideoDecode.Where(_ => random.Next(8) != 0).ToArray();
        var attempt = new FilmAttemptFacts(!Rarely(random), Rarely(random), !Rarely(random), Rarely(random), Rarely(random),
            Device.VideoDecode.Where(_ => random.Next(8) != 0).ToArray(), claims, Rarely(random), Pick(random, "rav1g", "rav1g", "dav1d"),
            Rarely(random), Pick(random, 100, 100, 80, 203, 400, 79, 401));
        var console = new FilmConsoleFacts(FfmpegWrapperVersion.Value, ConsoleToneMapRuntime.IsAvailable, ConsoleToneMapRuntime.SupportsP010,
            ConsoleToneMapRuntime.SupportsDownscale, ConsoleToneMapRuntime.SupportsSdrDownscale, ConsoleToneMapRuntime.SupportsDitheredNv12,
            !Rarely(random), Pick<int?>(random, null, -1, 0, 1, 2, 3));
        return new(plan, Rarely(random) ? null : files[0].FileId, stream == 0, stream == 1, Pick(random, 0, 0.0005, 3, 1234.5674, 5400.0125),
            random.Next(2) == 0, Rarely(random), attempt, Pick<(int, int)?>(random, null, (1280, 720), (1920, 1080), (3840, 2160)),
            Pick<int?>(random, null, 24, 30, 36), console);
    }

    /// <summary>As ffmpeg-tune takes them: a tone map needs FFmpeg's own choice of decoder.</summary>
    private static DebugFfmpegInputTuning RandomTuning(Random random)
    {
        bool? Maybe() => Rarely(random) ? random.Next(2) == 0 : null;
        int? One(params int[] values) => Rarely(random) ? Pick(random, values) : null;
        var decoder = Rarely(random) ? Pick(random, DebugFfmpegDecoder.Auto, DebugFfmpegDecoder.System, DebugFfmpegDecoder.Software) : (DebugFfmpegDecoder?)null;
        var demux = random.Next(6);
        return new(ReadAhead: Maybe(), ReadSize: One(65_536, 1_048_576), BufferMs: One(0, 250, 5000), DecodeAheadFrames: One(0, 4, 32),
            Dav1dMaxFrameDelay: One(0, 2), DecodeThreadPriority: One(-1, 2), DecoderUseMaxResolution: One(0, 1), DecoderMaxDpbCount: One(6, 16),
            FilmGrain: Rarely(random) ? Pick(random, DebugFilmGrain.Dav1d, DebugFilmGrain.Off, DebugFilmGrain.GpuD3d11) : null, HdrSupport: Maybe(),
            Decoder: decoder,
            ToneMap: decoder == DebugFfmpegDecoder.Auto && random.Next(2) == 0 ? Pick(random, DebugToneMap.Off, DebugToneMap.Bt2390, DebugToneMap.Hable) : null,
            ColorInfo: Maybe(), FastSeek: Maybe(), DecoderPoolFromStream: Maybe(), SdrWhiteNits: One(80, 100, 300), DecoderThreads: One(1, 4),
            SoftwareFallback: Rarely(random), D3d12Probe: Rarely(random), AudioSwitchInPlaceOff: Rarely(random), DolbyUniformType: One(0, 1, 2),
            PcmUniformTypeOff: Rarely(random), TrueHdDecoderOff: Rarely(random), FlacDecoderOff: Rarely(random), SwrConverter: Rarely(random),
            OpusDecoder: Rarely(random), VorbisDecoder: Rarely(random), DvdSubDecoder: Rarely(random), DvbSubDecoder: Rarely(random),
            AlacDecoder: Rarely(random), Mp2Decoder: Rarely(random), PcmDecoder: Rarely(random), StartStack: One(1, 64), CodecPar: Rarely(random),
            DolbyRoute: Rarely(random) ? Pick(random, DolbyDecoderRoute.FFmpeg, DolbyDecoderRoute.System, DolbyDecoderRoute.SystemForAtmos) : null,
            DolbyLevelMatch: Maybe(), DemuxShadow: demux is 1 or 2, DemuxPackets: demux == 2, DemuxPlay: demux == 3, DemuxOff: demux == 4,
            OpenAt: Rarely(random) ? Pick(random, DebugOpenAt.Window, DebugOpenAt.Exact, DebugOpenAt.Seek, DebugOpenAt.Off) : null);
    }
}
