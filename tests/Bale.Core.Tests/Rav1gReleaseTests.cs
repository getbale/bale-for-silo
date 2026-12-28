using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using System.Text.Json;
using System.Xml.Linq;
using static Bale.Core.Tests.TitleTestSupport;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// rav1g is the default AV1 decoder in release builds too (owner, 2026-11-26): rav1g, the fork's in-open dav1d fallback,
/// one dav1d remount, then the ordinary replan; AV1 claimed up to 2160p60 at the 40 Mbps soft ceiling with a usable
/// rav1g.dll, dav1d's 1080p60 without. This project compiles with DEBUG_SERVER, so release builds are checked two ways:
/// the decisions themselves (Rust, through Core), and the Xbox sources as a BaleDebugServer=false build compiles them
/// (their DEBUG_SERVER regions removed).
/// </summary>
public sealed class Rav1gReleaseTests
{
    private static readonly HardwareDecodeLimits Series = new(H264: new(1920, 1080), HevcMain: new(7680, 4320),
        HevcMain10: new(7680, 4320), Vp9Profile0: new(3840, 2160), Vp9Profile2: new(3840, 2160), Vc1: new(1920, 1080),
        Mpeg2: new(1920, 1080));

    private static PlaybackPlan Plan(long height) => new()
    {
        PlanId = "plan", Delivery = "original_http",
        Source = new PlaybackSource
        {
            MediaFileId = "file", VideoCodec = "av1", AudioCodec = "opus", BitDepth = 10, Width = height * 16 / 9, Height = height,
        },
    };

    private static FileVersion Version(long height, long kbps, string rate = "60", string id = "file") => new()
    {
        FileId = id, CodecVideo = "av1", Container = "mkv",
        VideoTracks = [new() { Codec = "av1", Profile = "Main", BitDepth = 10, Width = height * 16 / 9, Height = height,
            FrameRate = rate, Bitrate = kbps, ColorPrimaries = "bt709", ColorTransfer = "bt709", ColorSpace = "bt709" }],
    };

    private static FullSourcePlan Opens(PlaybackPlan plan, FileVersion file, bool withdrawn = false, bool usable = true) =>
        FullFilmOpening.Of(new(plan, "file", false, false, 0, false, false, Usual with { Rav1gWithdrawn = withdrawn }, (1920, 1080), 24,
            Package with { Rav1gUsable = usable }), Files(file)).Source!;

    [Fact]
    public void SoftwareAv1TakesRav1gWithAUsableLibrary()
    {
        // As release builds route: the decoder is always rav1g, the library check decides.
        var plan = Plan(2160);
        var route = FilmRoutes.Decide(plan, false, sdrOutput: true, files: TitleTestSupport.Files(Version(2160, 30_000)));
        Assert.True(route.UseFfmpeg && route.SoftwareVideo);
        var rav1g = Opens(plan, Version(2160, 30_000)).Av1;
        Assert.True(rav1g.Rav1g);
        Assert.Equal(250, rav1g.BufferMs);
        Assert.Equal((1920, 1080), (rav1g.OutputWidth, rav1g.OutputHeight));
        // Once a rav1g mount failed, the attempt's remount is dav1d's.
        Assert.False(Opens(plan, Version(2160, 30_000), withdrawn: true).Av1.Rav1g);
        // The chain after a failure: one dav1d remount at 1080p and below, the replan above.
        Assert.True(Rav1gPolicy.RemountOnDav1d(true, true, false, false, false, false, 1080));
        Assert.False(Rav1gPolicy.RemountOnDav1d(true, true, false, false, false, false, route.VideoHeight));
    }

    [Fact]
    public void AMissingOrUnusableLibraryKeepsDav1dAt1080p60()
    {
        // When it is unusable: native/bale-core/src/av1_decoder.rs and native/bale-native/src/console/tests.
        var opens = Opens(Plan(1080), Version(1080, 8_000), usable: false);
        Assert.False(opens.Av1.Rav1g);
        Assert.Equal(1000, opens.BufferMs);
        // The claim stays dav1d's 1080p60 (native/bale-core/src/evidence/console.rs passes the library's verdict).
        var claims = ConsoleEvidence.ForHardware(Series, rav1g: false);
        var av1 = Assert.Single(claims.VideoDecode, decode => decode.Codec == "av1");
        Assert.Equal(("dav1d", 1920, 1080, 60.0, (int?)null),
            (av1.DecoderName!, av1.MaxWidth ?? 0, av1.MaxHeight ?? 0, av1.MaxFrameRate ?? 0, av1.MaxBitrateKbps));
    }

    [Fact]
    public void TheClaimReaches2160p60AtThe40MbpsSoftCeilingWithAUsableLibrary()
    {
        var claims = ConsoleEvidence.ForHardware(Series, rav1g: true).VideoDecode;
        Assert.Equal(new (string?, int, int, double, int?)[] { ("dav1d", 1920, 1080, 60.0, null), ("rav1g", 3840, 2160, 60.0, 40_000) },
            claims.Where(decode => decode.Codec == "av1").Select(decode =>
                (decode.DecoderName, decode.MaxWidth ?? 0, decode.MaxHeight ?? 0, decode.MaxFrameRate ?? 0, decode.MaxBitrateKbps)));
        // Auto's display matching reads the same bounds the server does (videoDecodeTakesSourceV3): 4K60 AV1 at or under
        // 40 Mbps is playable, faster is not; at 1080p dav1d's unbounded entry keeps admitting any bitrate.
        var versions = new[] { Version(2160, 50_000), Version(2160, 40_000, id: "40"), Version(1080, 70_000, id: "hd") };
        Assert.Equal("40", AutosFile(versions, new(2160, claims)));
        var dav1d = ConsoleEvidence.ForHardware(Series).VideoDecode;
        Assert.Equal("hd", AutosFile(versions, new(2160, dav1d)));
        // The start request carries the ceiling as max_bitrate_kbps.
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            ConsoleEvidence.ForHardware(Series, rav1g: true), PlaybackTestSupport.Identity);
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(start, PlaybackJson.Default.PlaybackStartRequestV3));
        var rav1g = json.RootElement.GetProperty("client_capabilities").GetProperty("video_decode").EnumerateArray()
            .Single(decode => decode.GetProperty("decoder_name").GetString() == "rav1g");
        Assert.Equal(40_000, rav1g.GetProperty("max_bitrate_kbps").GetInt32());
        Assert.Equal(60, rav1g.GetProperty("max_frame_rate").GetDouble());
        Assert.False(rav1g.GetProperty("hardware").GetBoolean());
        // Consoles without measured software video (Xbox One, no AVX2) claim no software AV1 at all, rav1g's included.
        Assert.DoesNotContain(SoftwareDecodePolicy.ForSoftwareVideo(ConsoleEvidence.ForHardware(Series, rav1g: true), false).VideoDecode,
            decode => decode.Codec == "av1");
    }

    [Fact]
    public void TheReleasePlayerAsksForClaimsWithRav1g()
    {
        // What they are: native/bale-core/src/evidence/console/tests.rs. When the library is looked at: native/bale-native/src/console.
        Assert.Contains("internal static async Task<(DeviceCapabilities Capabilities, bool SoftwareVideo, bool Rav1g)> DetectAsync(bool rav1g = true, bool hardwareOnlyAbove1080p = false)",
            Release("PlaybackClaims.cs.txt"));
        var player = Release("PlayerPage.cs.txt");
        Assert.Contains("var (capabilities, softwareVideo, rav1g) = await PlaybackClaims.DetectAsync(hardwareOnlyAbove1080p: attempt.HardwareOnlyAbove1080p);", player);
        Assert.Contains("public string Av1Decoder => \"rav1g\";", player);
        Assert.Contains("var capabilities = await DetectClaimsAsync(attempt);", player);
        Assert.DoesNotContain("ZeroCopyRuntime.Register()", player);
        Assert.DoesNotContain("DisplayVersionMatch", player);
    }

    [Fact]
    public void ReleaseMountsTakeTheRav1gRouteItsGuardBufferAndOneDav1dRemount()
    {
        var media = Release("PlayerPage.Media.cs.txt");
        Assert.Contains("attempt.Av1Decoder, attempt.Rav1gRemounted, attempt.SdrWhiteNits);", media);
        Assert.Contains("ConsoleToneMapRuntime.SupportsDitheredNv12, Rav1gLibrary.Usable, dolbyOutput);", media);
        Assert.DoesNotContain("WriteOverrides", media);
        // Whether rav1g does decode it, its guard and its output's check: native/bale-native/src/film (source.rs, gpu_tests.rs).
        var mount = Release("xbox-src/PlayerPage.Mount.cs");
        Assert.Contains("public bool Rav1gRoute => Opens?.Source?.Rav1g == true;", mount);
        Assert.Contains("public bool Rav1gActive => Film.Now().IsRav1g;", mount);
        var source = Open(film: "av1 hdr10 4k").Source!;
        Assert.True(source.Rav1g && source.Guard!.Rav1g!.SdrDisplay && source.BufferMs == source.Av1.BufferMs && source.BufferMs == 250);
        Assert.DoesNotContain("DebugRav1gLog", media);
        Assert.DoesNotContain("DebugRav1gTuning", media);
        var player = Release("PlayerPage.cs.txt");
        Assert.Contains("public bool Rav1gRemounted { get; set; }", player);
        Assert.Contains("Rav1gPolicy.RemountOnDav1d(failedMount.Rav1gRoute, failedMount.Rav1gActive,", player);
        Assert.Contains("await RemountSamePlanAsync(attempt, position, \"player: rav1g failed; remounting the same plan on dav1d\");", player);
        // The remount comes before the single replan, after the console-downscale one.
        Assert.True(player.IndexOf("Rav1gPolicy.RemountOnDav1d(", StringComparison.Ordinal)
            > player.IndexOf("attempt.SdrDownscaleDeclined = true;", StringComparison.Ordinal));
        Assert.True(player.IndexOf("Rav1gPolicy.RemountOnDav1d(", StringComparison.Ordinal)
            < player.IndexOf("attempt.Replanned = true;", StringComparison.Ordinal));
        // The HUD names rav1g's D3D11 engine (native/bale-core/src/film_streams/tests.rs).
        Assert.Contains("VideoDecoderName = video.Decoder,", Read("PlayerPage.HudStats.cs.txt"));
    }

    [Fact]
    public void ReleaseConfigurationAppliesTheRav1gKeysWithoutTheDebugKnobs()
    {
        // Without a tuning, as release builds ask (PlayerPage.Media.cs writes the overrides under DEBUG_SERVER only).
        var opening = Open(film: "av1 hdr10 4k");
        var keys = opening.Source!.Settings.Options.Select(option => option[0]).ToArray();
        foreach (var key in new[] { "bale_av1_decoder", "bale_av1_fallback_max_height", "bale_decode_ahead_frames",
            "bale_gpu_output_textures", "bale_tonemap", "bale_tonemap_output_width", "bale_rav1g_display", "bale_film_grain_mode" })
            Assert.Contains(key, keys);
        // The provider's knobs, its log and the zero-copy path stay debug-only.
        Assert.DoesNotContain("bale_rav1g_perf", keys);
        Assert.DoesNotContain("bale_zero_copy", keys);
        Assert.DoesNotContain("bale_d3d11_upload", keys);
    }

    [Fact]
    public void TheDebugSwitchesStayDebugOnlyWithTheReleaseDefaults()
    {
        foreach (var file in new[] { "DebugAv1DecoderSwitch.cs.txt", "DebugAv1ClaimSwitch.cs.txt" })
        {
            var text = Read(file);
            Assert.StartsWith("#if DEBUG_SERVER", text);
            Assert.Equal("", Release(file).Trim());
        }
        Assert.Contains("private static string _mode = \"rav1g\";", Read("DebugAv1DecoderSwitch.cs.txt"));
        Assert.Contains("private static int _maxHeight = 2160;", Read("DebugAv1ClaimSwitch.cs.txt"));
        Assert.Equal("rav1g", DebugAv1DecoderSwitch.Mode);
        Assert.Equal(2160, DebugAv1ClaimSwitch.MaxHeight);
        // The switches don't reach the release player or its claims.
        foreach (var file in new[] { "PlayerPage.cs.txt", "PlayerPage.Media.cs.txt", "PlaybackClaims.cs.txt", "xbox-src/Services/ConsoleFacts.cs" })
        {
            var release = Release(file);
            Assert.DoesNotContain("DebugAv1DecoderSwitch", release);
            Assert.DoesNotContain("DebugAv1ClaimSwitch", release);
        }
    }

    [Fact]
    public void EveryBuildPackagesThePinnedRav1gAndCiChecksEachPackage()
    {
        var project = XDocument.Parse(Read("Bale.Xbox.csproj.txt"));
        var rav1g = project.Descendants("Content").Where(content => content.Attribute("Include")!.Value.Contains(@".cache\rav1g\")).ToArray();
        Assert.Equal(2, rav1g.Length);
        Assert.All(rav1g, content =>
        {
            var condition = content.Parent!.Attribute("Condition")!.Value;
            Assert.Equal(@"Exists('$(MSBuildThisFileDirectory)..\..\.cache\rav1g\rav1g.dll')", condition);
            Assert.DoesNotContain("BaleDebugServer", condition);
        });
        Assert.Contains(rav1g, content => content.Attribute("Link")!.Value == "rav1g.dll");
        Assert.Contains(rav1g, content => content.Attribute("Link")!.Value == @"Licenses\rav1g\%(RecursiveDir)%(Filename)%(Extension)");
        // CI restores the pinned, hash-checked release for every matrix entry, production included, and checks each package.
        var ci = Read("ci.yml.txt");
        var restore = ci[ci.IndexOf("- name: Download and verify pinned rav1g.dll", StringComparison.Ordinal)..];
        restore = restore[..restore.IndexOf("- name:", 10, StringComparison.Ordinal)];
        Assert.Contains("run: |\n          ./scripts/restore-rav1g.ps1 -DebugServer '${{ matrix.debug_server }}'", restore);
        Assert.DoesNotContain("if:", restore);
        var check = ci[ci.IndexOf("- name: Check packaged rav1g.dll", StringComparison.Ordinal)..];
        check = check[..check.IndexOf("- name:", 10, StringComparison.Ordinal)];
        Assert.DoesNotContain("if:", check);
        Assert.Contains("./scripts/check-rav1g-package.ps1 -PackagePath $package.FullName -DebugServer '${{ matrix.debug_server }}' -Dumpbin $dumpbin.FullName", check);
        Assert.Contains("debug_server: ${{ fromJSON(inputs.production && '[\"true\", \"false\"]' || '[\"true\"]') }}", ci);
        var script = Read("check-rav1g-package.ps1.txt");
        Assert.DoesNotContain("$DebugServer -eq 'false') {", script);
        Assert.Contains("if (-not $pin) {", script);
        Assert.Contains("if ($actual -cne $pin.dll_sha256)", script);
        Assert.Contains("foreach ($debugServer in @('true', 'false'))", Read("test-rav1g-checks.ps1.txt"));
    }

    [Fact]
    public void AManualRunCanPackageATestRav1gBuildInTheDebugServerPackageAlone()
    {
        var ci = Read("ci.yml.txt");
        // Four optional string inputs, empty by default; the production input's block stays as it was.
        var inputs = new[] { "rav1g_test_tag", "rav1g_test_dll_sha256", "rav1g_test_header_sha256", "rav1g_test_licenses_sha256" };
        foreach (var input in inputs)
        {
            var block = ci[ci.IndexOf($"\n      {input}:\n", StringComparison.Ordinal)..];
            block = block[..block.IndexOf("default: ''\n", StringComparison.Ordinal)];
            Assert.Contains("type: string\n        required: false\n", block);
            // They reach the job through its environment only, never as script text.
            Assert.Contains($": ${{{{ inputs.{input} }}}}\n", ci);
            Assert.Equal(1, ci.Split($"inputs.{input} }}}}").Length - 1);
        }
        var xbox = ci[ci.IndexOf("\n  xbox:\n", StringComparison.Ordinal)..];
        foreach (var variable in new[] { "RAV1G_TEST_TAG: ${{ inputs.rav1g_test_tag }}", "RAV1G_TEST_DLL_SHA256: ${{ inputs.rav1g_test_dll_sha256 }}",
            "RAV1G_TEST_HEADER_SHA256: ${{ inputs.rav1g_test_header_sha256 }}", "RAV1G_TEST_LICENSES_SHA256: ${{ inputs.rav1g_test_licenses_sha256 }}" })
            Assert.Contains($"      {variable}\n", xbox[..xbox.IndexOf("    steps:\n", StringComparison.Ordinal)]);
        // A production run refuses a test tag in every matrix entry, as the job's first step.
        var steps = xbox[xbox.IndexOf("    steps:\n", StringComparison.Ordinal)..];
        Assert.StartsWith("    steps:\n      # A test build of rav1g", steps);
        var guard = steps[steps.IndexOf("- name: Refuse a test rav1g build in a production run", StringComparison.Ordinal)..];
        guard = guard[..guard.IndexOf("\n      - ", StringComparison.Ordinal)];
        Assert.Contains("if: inputs.production && inputs.rav1g_test_tag\n", guard);
        Assert.Contains("run: throw 'rav1g_test_tag is for debug-server builds only;", guard);
        Assert.True(steps.IndexOf("- name: Refuse a test rav1g build in a production run", StringComparison.Ordinal)
            < steps.IndexOf("- uses: actions/checkout@v7", StringComparison.Ordinal));
        // The restore and the package check get the same four values; the scripts refuse them in production too.
        const string values = "-TestTag $env:RAV1G_TEST_TAG `\n            -TestDllSha256 $env:RAV1G_TEST_DLL_SHA256 -TestHeaderSha256 $env:RAV1G_TEST_HEADER_SHA256 `\n            -TestLicensesSha256 $env:RAV1G_TEST_LICENSES_SHA256";
        Assert.Contains("./scripts/restore-rav1g.ps1 -DebugServer '${{ matrix.debug_server }}' " + values, ci);
        Assert.Contains("./scripts/check-rav1g-package.ps1 -PackagePath $package.FullName -DebugServer '${{ matrix.debug_server }}' -Dumpbin $dumpbin.FullName `\n"
            + "            -TestTag $env:RAV1G_TEST_TAG -TestDllSha256 $env:RAV1G_TEST_DLL_SHA256 -TestHeaderSha256 $env:RAV1G_TEST_HEADER_SHA256 `\n"
            + "            -TestLicensesSha256 $env:RAV1G_TEST_LICENSES_SHA256", ci);
        var common = Read("rav1g-common.ps1.txt");
        Assert.Contains("if ($DebugServer -cne 'true') {", common);
        // A test build comes from the pin's repository; the pin itself is never edited for one.
        using var pin = JsonDocument.Parse(Read("rav1g.json"));
        if (pin.RootElement.GetProperty("release_repository").GetString() is { } repository)
            Assert.Contains($"$Rav1gTestRepository = '{repository}'", common);
        foreach (var script in new[] { "restore-rav1g.ps1.txt", "check-rav1g-package.ps1.txt" })
            Assert.Contains("$pin = Get-Rav1gBuildPin -PinPath $PinPath -DebugServer $DebugServer -TestTag $TestTag -TestDllSha256 $TestDllSha256 `\n"
                + "    -TestHeaderSha256 $TestHeaderSha256 -TestLicensesSha256 $TestLicensesSha256", Read(script));
        Assert.Contains("TEST rav1g build from tag $($pin.release_tag) ($($pin.release_repository)) instead of the scripts/rav1g.json pin",
            Read("restore-rav1g.ps1.txt"));
        // The fixtures run the test build both ways in CI's script tests.
        var fixtures = Read("test-rav1g-checks.ps1.txt");
        Assert.Contains("Assert-Throws { Restore-Test $test 'false' } 'test builds are for debug-server packages only'", fixtures);
        Assert.Contains("Assert-Throws { Test-Package $testPackaged 'false' -Test $test } 'test builds are for debug-server packages only'", fixtures);
    }

    /// <summary>The source as a release (BaleDebugServer=false) build compiles it: every DEBUG_SERVER region removed.</summary>
    internal static string Release(string file)
    {
        var debug = false;
        return string.Join('\n', Read(file).Split('\n').Where(line =>
        {
            if (line == "#if DEBUG_SERVER") { debug = true; return false; }
            if (line == "#else") { debug = !debug; return false; }
            if (line == "#endif") { debug = false; return false; }
            return !debug;
        }));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
