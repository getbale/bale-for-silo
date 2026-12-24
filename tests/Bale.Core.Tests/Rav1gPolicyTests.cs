using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public sealed class Rav1gPolicyTests
{
    private static PlaybackPlan Plan(long? depth = 10) => new()
    {
        Source = new() { MediaFileId = "file", VideoCodec = "av1", BitDepth = depth },
    };

    private static FileVersion Version(string primaries = "bt709", string transfer = "bt709", string space = "bt709",
        string rate = "24000/1001") => new()
    {
        FileId = "file", CodecVideo = "av1", Container = "mkv",
        VideoTracks = [new() { Codec = "av1", ColorPrimaries = primaries, ColorTransfer = transfer, ColorSpace = space,
            FrameRate = rate, Width = 3840, Height = 2160 }],
    };

    private static PlaybackRouteDecision Route(bool software = true, string codec = "av1", long width = 3840, long height = 2160) =>
        new(UseFfmpeg: true, SoftwareVideo: software, VideoCodec: codec, AudioCodec: "opus", AudioOrdinal: null,
            VideoWidth: width, VideoHeight: height);

    private static Rav1gRouteDecision Decide(string selected = "rav1g", PlaybackRouteDecision? route = null,
        (int, int)? display = null, bool sdr = true, bool withdrawn = false, FileVersion? version = null, bool usable = true) =>
        Rav1gPolicy.Route(selected, route ?? Route(), Plan(), Files(version ?? Version()), display ?? (1920, 1080), sdr, withdrawn, usable);

    [Fact]
    public void OnlyTheSwitchOnASoftwareAv1RouteTakesRav1g()
    {
        Assert.True(Decide().Rav1g);
        Assert.False(Decide("dav1d").Rav1g);
        // No usable rav1g.dll: the mount is dav1d's, with dav1d's own tuning.
        Assert.Equal(Decide("dav1d"), Decide(usable: false));
        Assert.False(Decide(withdrawn: true).Rav1g);
        Assert.False(Decide(route: Route(software: false)).Rav1g);
        Assert.False(Decide(route: Route(codec: "mpeg4")).Rav1g);
        var dav1d = Decide("dav1d");
        Assert.Null(dav1d.BufferMs);
        Assert.Null(dav1d.DecodeAheadFrames);
        Assert.Null(dav1d.OutputWidth);
        Assert.False(dav1d.ToneMap);
    }

    [Fact]
    public void Rav1gRouteBuffersLikeDav1dAndDownscalesThroughTheStage()
    {
        var decision = Decide();
        // 250 ms at every resolution (owner, 2026-11-18); the texture cap follows the frame rate (23.976 fps here).
        Assert.Equal(250, decision.BufferMs);
        Assert.Equal(250, Decide(route: Route(width: 1920, height: 1080)).BufferMs);
        Assert.Equal(12, decision.OutputTextures);
        Assert.Equal(8, decision.DecodeAheadFrames);
        Assert.Equal(8, Decide(route: Route(width: 1920, height: 1080)).DecodeAheadFrames);
        Assert.Equal((1920, 1080), (decision.OutputWidth, decision.OutputHeight));
        Assert.True(decision.ToneMap);
        Assert.Equal(new Av1SourceFacts(10, 2, 5, 1, 24000.0 / 1001), decision.Source);
        // 60 fps: the same 250 ms, a larger cap so the buffer never waits for a texture (15 + 4 + 2).
        Assert.Equal(250, Decide(version: Version(rate: "60")).BufferMs);
        Assert.Equal(21, Decide(version: Version(rate: "60")).OutputTextures);
        var fits = Decide(route: Route(width: 1920, height: 1080), sdr: false);
        Assert.Null(fits.OutputWidth);
        Assert.Null(fits.OutputHeight);
        Assert.False(fits.ToneMap);
        // SDR larger than the display is rav1g's downscale stage; PQ is the tone map's or passes through.
        Assert.True(decision.DownscaleStage);
        Assert.False(fits.DownscaleStage);
        Assert.False(Decide(version: Version("bt2020", "smpte2084", "bt2020nc")).DownscaleStage);
    }

    [Theory]
    [InlineData(true, true, false, false, false, false, true)]
    [InlineData(false, true, false, false, false, false, false)]
    [InlineData(true, false, false, false, false, false, false)]
    [InlineData(true, true, true, false, false, false, false)]
    [InlineData(true, true, false, true, false, false, false)]
    [InlineData(true, true, false, false, true, false, false)]
    [InlineData(true, true, false, false, false, true, false)]
    public void FailedRav1gMountRemountsOnceOnDav1d(bool route, bool active, bool remounted, bool hdr, bool subtitle,
        bool budget, bool expected) =>
        Assert.Equal(expected, Rav1gPolicy.RemountOnDav1d(route, active, remounted, hdr, subtitle, budget, 1080));

    [Theory]
    [InlineData(720L, true)]
    [InlineData(1080L, true)]
    [InlineData(1081L, false)]
    [InlineData(2160L, false)]
    [InlineData(null, false)]
    [InlineData(0L, false)]
    [InlineData(-1L, false)]
    public void Dav1dRemountRequiresAKnownSourceAtMost1080(long? height, bool expected) =>
        Assert.Equal(expected, Rav1gPolicy.RemountOnDav1d(true, true, false, false, false, false, height));

    [Theory]
    [InlineData("Bale rav1g: loaded rav1g 0.4.0 (interface 1)\n", "loaded")]
    [InlineData("Bale rav1g: active 3840x2160 bits=10 slots=3 parse=1 threads=2 device=501.5 MiB", "active")]
    [InlineData("Bale rav1g: fallback to dav1d (library missing, status=0x8007007E)", "fallback")]
    [InlineData("Bale rav1g: stream failed (decode, hr=0x80042B23)", "failed")]
    [InlineData("Bale rav1g: output 1920x1080 P010 processed hdr=0", "output")]
    [InlineData("Bale rav1g: destroyed (frames=10 discarded=0 images created=8 peak in use=8 blocked=3 output created=5)", "destroyed")]
    [InlineData("Bale rav1g: the renderer device is on another adapter", "other")]
    public void ParsesTheForksLogLines(string line, string kind)
    {
        var parsed = Rav1gPolicy.ParseLog(line);
        Assert.NotNull(parsed);
        Assert.Equal(kind, parsed.Kind);
        Assert.Equal(line[Rav1gPolicy.LogPrefix.Length..].TrimEnd('\n'), parsed.Detail);
    }

    [Fact]
    public void OtherLinesAreNotRav1g()
    {
        Assert.Null(Rav1gPolicy.ParseLog("Bale tone map: request ignored"));
        Assert.Null(Rav1gPolicy.ParseLog(""));
    }

    [Fact]
    public void DescribesWhichDecoderTheOpenUsed()
    {
        Assert.Equal("dav1d · switch dav1d", Rav1gPolicy.Describe("dav1d", false, null, false, null, null, null, null, false));
        Assert.Equal("rav1g direct · output 1920x1080 NV12 direct hdr=0",
            Rav1gPolicy.Describe("rav1g", true, null, true, "direct", null, null, "output 1920x1080 NV12 direct hdr=0", false));
        Assert.Equal("dav1d (rav1g fallback to dav1d (library missing, status=0x8007007E)) · rav1g.dll not packaged",
            Rav1gPolicy.Describe("rav1g", true, "rav1g.dll not packaged", false, "dav1d", "fallback to dav1d (library missing, status=0x8007007E)",
                null, null, false));
        Assert.Equal("rav1g failed: stream failed (decode, hr=0x80042B23)",
            Rav1gPolicy.Describe("rav1g", true, null, true, null, null, "stream failed (decode, hr=0x80042B23)", null, false));
        Assert.Equal("dav1d (remounted after a rav1g failure) · switch rav1g",
            Rav1gPolicy.Describe("rav1g", false, null, false, null, null, null, null, true));
        // Without a usable library the route never asked for rav1g (release and debug alike).
        Assert.Equal("dav1d (rav1g unavailable) · switch rav1g · rav1g.dll not packaged",
            Rav1gPolicy.Describe("rav1g", false, "rav1g.dll not packaged", false, null, null, null, null, false));
    }

    [Fact]
    public void ARestingHomePrewarmsOnlyWithAnAv1Title()
    {
        static uint? Bits(Av1Title? title, string selected = "rav1g", bool libraryUsable = true, bool softwareVideo = true, bool sdrDisplay = true) =>
            Rav1gPolicy.PrewarmHome(selected, libraryUsable, softwareVideo, title, 1920, 1080, sdrDisplay);
        // rav1g.h: BIT_DEPTH_8 = 1, BIT_DEPTH_10 = 2, DISPLAY_SDR = 4, DISPLAY_PQ = 8; never PREPARE_ONLY.
        var hd = new Av1Title("1080P", null);
        Assert.Equal(1u, Bits(hd));
        Assert.Equal(1u | 4u, Bits(new("4K", null)));
        Assert.Equal(2u | 8u, Bits(new("4K", "HDR10")));
        Assert.Equal(2u, Bits(new("4K", "HDR10"), sdrDisplay: false));
        Assert.Null(Bits(null));
        // As the Detail page's: only where a playback would take rav1g.
        Assert.Null(Bits(hd, selected: "dav1d"));
        Assert.Null(Bits(hd, libraryUsable: false));
        Assert.Null(Bits(hd, softwareVideo: false));
    }

    [Fact]
    public void PrewarmPrepareBitsComeFromTheVersionAndTheDisplay()
    {
        static TitleFiles Version(int? depth, string transfer, string primaries, int width, int height) => Files(new FileVersion
        {
            FileId = "file", CodecVideo = "av1",
            VideoTracks = [new VideoTrack { BitDepth = depth, ColorTransfer = transfer, ColorPrimaries = primaries, Width = width, Height = height }],
        });
        Assert.Equal(0x4000000Au, Rav1gPolicy.PrewarmPrepare(Version(10, "smpte2084", "bt2020", 3840, 2160), "file", 1920, 1080, true));
        Assert.Equal(0x40000002u, Rav1gPolicy.PrewarmPrepare(Version(10, "smpte2084", "bt2020", 3840, 2160), "file", 3840, 2160, false));
        Assert.Equal(0x40000002u, Rav1gPolicy.PrewarmPrepare(Version(10, "bt709", "bt709", 1920, 1080), "file", 1920, 1080, true));
        Assert.Equal(0x40000005u, Rav1gPolicy.PrewarmPrepare(Version(8, "bt709", "bt709", 3840, 2160), "file", 1920, 1080, true));
        Assert.Null(Rav1gPolicy.PrewarmPrepare(Version(null, "bt709", "bt709", 1920, 1080), "file", 1920, 1080, true));
        Assert.Null(Rav1gPolicy.PrewarmPrepare(TitleFiles.None, "file", 1920, 1080, true));
        Assert.True(Rav1gPolicy.PrewarmPrepareSupported("2.1.0-bale.86"));
        Assert.False(Rav1gPolicy.PrewarmPrepareSupported("2.1.0-bale.85"));
    }

    [Fact]
    public void TheLibraryIsUsableOnlyAsTheForkLoadsIt()
    {
        Assert.Equal(new Rav1gLibraryStatus(true, "rav1g.dll usable (interface 4)"), Rav1gPolicy.Library(true, true, null, 4));
        Assert.Equal(new Rav1gLibraryStatus(false, "rav1g.dll not packaged"), Rav1gPolicy.Library(false, false, null, null));
        Assert.Equal(new Rav1gLibraryStatus(false, "rav1g.dll failed to load"), Rav1gPolicy.Library(true, false, null, null));
        Assert.Equal(new Rav1gLibraryStatus(false, "rav1g.dll lacks rav1g_decoder_drain"),
            Rav1gPolicy.Library(true, true, "rav1g_decoder_drain", 4));
        Assert.Equal(new Rav1gLibraryStatus(false, "rav1g.dll interface 2, expected 4"), Rav1gPolicy.Library(true, true, null, 2));
        Assert.False(Rav1gPolicy.Library(true, true, null, null).Usable);
        Assert.Equal(4u, Rav1gPolicy.LibraryAbiVersion);
        Assert.Equal(14, Rav1gPolicy.LibraryExports.Count);
    }

    [Theory]
    [InlineData("2.1.0-bale.48", true)]
    [InlineData("2.1.0-bale.52", true)]
    [InlineData("2.1.0-bale.47", false)]
    [InlineData("2.1.0", false)]
    [InlineData("", false)]
    public void PrewarmNeedsTheBale48Export(string version, bool supported) =>
        Assert.Equal(supported, Rav1gPolicy.PrewarmSupported(version));

    [Theory]
    [InlineData(0, "started")]
    [InlineData(1, "already started")]
    [InlineData(-1, "failed (could not start its thread)")]
    [InlineData(2, "unexpected return 2")]
    public void PrewarmReturnReadsAsTheForkDocumentsIt(int code, string expected) =>
        Assert.Equal(expected, Rav1gPolicy.PrewarmResult(code));

    private static FileVersion DetailVersion(string codec, long height, long? kbps, string? profile) => new()
    {
        FileId = "file", CodecVideo = codec, Container = "mkv",
        VideoTracks = [new() { Codec = codec, Profile = profile, BitDepth = 10, Width = height * 16 / 9, Height = height,
            FrameRate = "24000/1001", Bitrate = kbps }],
    };

    [Theory]
    // 4K inside rav1g's 2160p60 40 Mbps entry, an unknown bitrate (passes, as at the server), and 1080p at any bitrate:
    // dav1d's entry admits it, and the route still decodes it on rav1g.
    [InlineData("av1", 2160, 30_000L, "Main", true)]
    [InlineData("av1", 2160, null, "Main", true)]
    [InlineData("av1", 1080, 80_000L, "Main", true)]
    // The server transcodes these, so they never reach rav1g: above the soft ceiling, 8K, High profile, other codecs.
    [InlineData("av1", 2160, 45_000L, "Main", false)]
    [InlineData("av1", 4320, 20_000L, "Main", false)]
    [InlineData("av1", 1080, 8_000L, "High", false)]
    [InlineData("hevc", 2160, 30_000L, "Main 10", false)]
    public void TheDetailPrewarmsOnlyAVersionThatWillPlayOnRav1g(string codec, long height, long? kbps, string profile, bool prewarm)
    {
        var files = Files(DetailVersion(codec, height, kbps, profile));
        Assert.Equal(prewarm, Rav1gPolicy.PrewarmCandidate("rav1g", rav1gClaim: true, libraryUsable: true, softwareVideo: true, files, "file"));
        // Never with an unusable rav1g.dll, on a console without software video (no AV1 claim), with the dav1d switch, or
        // before the page has a version.
        Assert.False(Rav1gPolicy.PrewarmCandidate("rav1g", true, libraryUsable: false, softwareVideo: true, files, "file"));
        Assert.False(Rav1gPolicy.PrewarmCandidate("rav1g", true, true, softwareVideo: false, files, "file"));
        Assert.False(Rav1gPolicy.PrewarmCandidate("dav1d", true, true, true, files, "file"));
        Assert.False(Rav1gPolicy.PrewarmCandidate("rav1g", true, true, true, files, null));
    }

    [Fact]
    public void WithoutRav1gsClaimOnly1080pAv1StillPlaysOnRav1g()
    {
        // Debug av1-claim 1080: 4K AV1 is transcoded; 1080p is admitted by dav1d's entry and decodes on rav1g.
        Assert.False(Rav1gPolicy.PrewarmCandidate("rav1g", rav1gClaim: false, true, true, Files(DetailVersion("av1", 2160, 30_000, "Main")), "file"));
        Assert.True(Rav1gPolicy.PrewarmCandidate("rav1g", rav1gClaim: false, true, true, Files(DetailVersion("av1", 1080, 8_000, "Main")), "file"));
    }
}
