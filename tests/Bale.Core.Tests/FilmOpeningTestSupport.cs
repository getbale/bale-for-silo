using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>Films, and what they are opened with on a 1080p television without HDR.</summary>
internal static class FilmOpeningTestSupport
{
    internal sealed record Film(string Name, PlaybackPlan Plan, FileVersion File);

    /// <summary>One film of every kind that is opened differently.</summary>
    internal static IReadOnlyList<Film> Films { get; } =
    [
        Sdr("h264 1080p", "h264", "High", 8, 1920, 1080, 23.976),
        Sdr("h264 4k", "h264", "High", 8, 3840, 2160, 30),
        Sdr("h264 10 bit", "h264", "High 10", 10, 1920, 1080, 23.976),
        Sdr("h264 4:2:2 at 60", "h264", "High 4:2:2", 10, 1920, 1080, 59.94, "yuv422p10le"),
        Sdr("hevc 1080p", "hevc", "Main", 8, 1920, 1080, 25),
        Sdr("hevc 4k 10 bit", "hevc", "Main 10", 10, 3840, 2160, 23.976),
        Sdr("hevc 12 bit", "hevc", "Rext", 12, 1920, 1080, 24, "yuv420p12le"),
        Hdr("hevc hdr10 4k", "hevc", 3840, 2160, "smpte2084", "hdr10"),
        Hdr("hevc hdr10 1080p", "hevc", 1920, 1080, "smpte2084", "hdr10"),
        Hdr("hevc hdr10 12 bit", "hevc", 1920, 1080, "smpte2084", "hdr10", "Rext", 12),
        Hdr("hevc hlg", "hevc", 3840, 2160, "arib-std-b67", "hlg"),
        Hdr("vp9 hdr10", "vp9", 3840, 2160, "smpte2084", "hdr10"),
        Sdr("vp9 4k", "vp9", "Profile 0", 8, 3840, 2160, 60),
        Hdr("av1 hdr10 4k", "av1", 3840, 2160, "smpte2084", "hdr10"),
        Sdr("av1 4k 60", "av1", "Main", 10, 3840, 2160, 59.94),
        Sdr("av1 1080p", "av1", "Main", 8, 1920, 1080, 23.976),
        Sdr("vc1", "vc1", "Advanced", 8, 1920, 1080, 23.976),
        Sdr("mpeg2", "mpeg2video", "Main", 8, 1920, 1080, 29.97),
        Sdr("mpeg4", "mpeg4", null, 8, 720, 480, 23.976),
        DolbyVision("dolby vision 8", 8, managed: false),
        DolbyVision("dolby vision 8 mapped", 8, managed: true),
        DolbyVision("dolby vision 7", 7, managed: false),
        DolbyVision("dolby vision 7 mapped", 7, managed: true),
        DolbyVision("dolby vision 5", 5, managed: false),
    ];

    internal static readonly DeviceCapabilities Device = SoftwareFallbackTests.Device;

    internal static readonly FilmAttemptFacts Usual = new(true, false, true, false, false, Device.VideoDecode, Device.VideoDecode, false,
        "rav1g", false, 100);
    internal static readonly FilmConsoleFacts Package = new(FfmpegWrapperVersion.Value, true, true, true, true, true, true, 0);

    /// <summary>One of <see cref="Films"/> as an original from its beginning; a tuning makes it a debug build's open.</summary>
    internal static FullFilmOpening Open(DebugFfmpegInputTuning? tuning = null, string film = "h264 1080p",
        Func<FilmOpeningQuestion, FilmOpeningQuestion>? change = null)
    {
        var (_, plan, file) = Films.Single(known => known.Name == film);
        var question = new FilmOpeningQuestion(plan, "file", false, false, 0, false, false, Usual, (1920, 1080), 24, Package,
            tuning is null ? null : tuning.WriteOverrides);
        return FullFilmOpening.Of(change?.Invoke(question) ?? question, TitleTestSupport.Files(file));
    }

    /// <summary>An option that FFmpegInteropX gets; null is one that isn't set.</summary>
    internal static string? Option(FullFilmOpening opening, string name) =>
        opening.Source!.Settings.Options.SingleOrDefault(option => option[0] == name)?[1];

    /// <summary>The same film as a remux that is played as it arrives.</summary>
    internal static PlaybackPlan Delivered(PlaybackPlan plan, string delivery) => new()
    {
        PlanId = plan.PlanId, PlanAttemptKey = plan.PlanAttemptKey, Delivery = delivery, Source = plan.Source, EffectiveRecipe = plan.EffectiveRecipe,
        SelectedTracks = plan.SelectedTracks,
        Stream = new() { Protocol = delivery.EndsWith("hls", StringComparison.Ordinal) ? "hls" : "http", Container = "mkv" },
    };

    // The films.

    private static Film Sdr(string name, string codec, string? profile, int depth, int width, int height, double fps,
        string? pixels = null, string audio = "aac")
    {
        var (plan, files) = SoftwareFallbackTests.File(codec, profile, depth, width, height, fps, pixels ?? (depth == 8 ? "yuv420p" : "yuv420p10le"));
        plan.SelectedTracks!.Audio!.Index = 1;
        plan.Source!.AudioCodec = audio;
        (files[0].VideoTracks![0].ColorTransfer, files[0].VideoTracks![0].ColorPrimaries, files[0].VideoTracks![0].ColorSpace) =
            ("bt709", "bt709", "bt709");
        files[0].AudioTracks = [new() { Codec = audio, Channels = 2 }, new() { Codec = "eac3", Channels = 6 }];
        return new(name, plan, files[0]);
    }

    private static Film Hdr(string name, string codec, int width, int height, string transfer, string range,
        string? profile = null, int depth = 10)
    {
        var film = Sdr(name, codec, profile ?? (codec == "hevc" ? "Main 10" : codec == "vp9" ? "Profile 2" : "Main"), depth, width,
            height, 23.976, $"yuv420p{depth}le", audio: "eac3");
        film.Plan.Source!.DynamicRange = range;
        film.Plan.DecisionReason = PlaybackProtocol.ClientManagedDynamicRangeReason;
        film.Plan.EffectiveRecipe = new() { VideoCodec = codec, DynamicRange = range };
        var track = film.File.VideoTracks![0];
        (track.ColorTransfer, track.ColorPrimaries, track.ColorSpace) = (transfer, "bt2020", "bt2020nc");
        return film;
    }

    private static Film DolbyVision(string name, int profile, bool managed)
    {
        var film = Hdr(name, "hevc", 3840, 2160, "smpte2084", "dolby_vision");
        var plan = film.Plan;
        plan.Source!.DolbyVisionProfile = profile;
        plan.Source.DvBlCompatId = profile == 8 ? 1 : profile == 7 ? 6 : 0;
        plan.EffectiveRecipe!.DynamicRange = managed ? "dolby_vision" : "hdr10";
        plan.DecisionReason = managed ? PlaybackProtocol.ClientManagedDynamicRangeReason
            : profile == 7 ? PlaybackProtocol.ClientDolbyVision7ToHdr10 : profile == 8 ? "client_dv8_base_layer" : null;
        if (profile == 7 && !managed)
            plan.Transformations = [new() { Name = PlaybackProtocol.ClientDolbyVision7ToHdr10, Executor = "client", RecipeVersion = "1",
                ValidatedClaims = ["dolby_vision_metadata_removed", "hdr10_base_layer_preserved", "enhancement_layer_discarded"] }];
        var track = film.File.VideoTracks![0];
        (track.DvProfile, track.DvConfigPresent, track.DvBlPresent, track.DvElPresent) = (profile, true, true, profile == 7);
        (track.DvBlCompatId, track.DvBlCompatIdPresent) = (plan.Source.DvBlCompatId, true);
        return film;
    }
}
