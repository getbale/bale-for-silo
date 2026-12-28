using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public sealed class Rav1gPlayerTests
{
    [Fact]
    public void SwitchStartsOnRav1gAndRejectsOtherNames()
    {
        var previous = DebugAv1DecoderSwitch.Mode;
        Assert.Equal("rav1g", previous);
        try
        {
            Assert.True(DebugAv1DecoderSwitch.TrySet("rav1g"));
            Assert.Equal("rav1g", DebugAv1DecoderSwitch.Mode);
            Assert.False(DebugAv1DecoderSwitch.TrySet("libaom"));
            Assert.False(DebugAv1DecoderSwitch.TrySet(null));
            Assert.Equal("rav1g", DebugAv1DecoderSwitch.Mode);
            Assert.True(DebugAv1DecoderSwitch.TrySet("dav1d"));
        }
        finally { DebugAv1DecoderSwitch.TrySet(previous); }
    }

    [Fact]
    public void LogObserverKeepsThisStreamsFirstFallbackAndFailureAndTheProcessLoadLine()
    {
        DebugRav1gLog.Observe("Bale rav1g: loaded rav1g 0.4.0-alpha.1 (interface 1)\n");
        DebugRav1gLog.Reset();
        DebugRav1gLog.Observe("Bale rav1g: active 1920x1080 bits=10 slots=3 parse=1 threads=2 device=120.0 MiB");
        DebugRav1gLog.Observe("Bale rav1g: output 1920x1080 P010 direct hdr=0");
        DebugRav1gLog.Observe("Bale rav1g: stream failed (decode, hr=0x80042B23)");
        DebugRav1gLog.Observe("Bale rav1g: stream failed (drain, hr=0x80042B24)");
        DebugRav1gLog.Observe("Bale tone map: request ignored");
        DebugRav1gLog.Observe(null);
        var log = DebugRav1gLog.Snapshot();
        Assert.Equal("loaded rav1g 0.4.0-alpha.1 (interface 1)", log.Loaded);
        Assert.Equal("output 1920x1080 P010 direct hdr=0", log.Output);
        Assert.Equal("stream failed (decode, hr=0x80042B23)", log.Failed);
        Assert.Null(log.Fallback);
        DebugRav1gLog.Reset();
        Assert.Null(DebugRav1gLog.Snapshot().Failed);
        Assert.NotNull(DebugRav1gLog.Snapshot().Loaded);
    }

    [Fact]
    public void FailedRav1gMountRemountsThroughTheSharedSamePlanPath()
    {
        var page = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.cs.txt"));
        Assert.Contains("Rav1gPolicy.RemountOnDav1d(failedMount.Rav1gRoute, failedMount.Rav1gActive,", page);
        Assert.Contains("attempt.Rav1gRemounted = true;\n            await RemountSamePlanAsync(attempt, position, \"player: rav1g failed; remounting the same plan on dav1d\");", page);
        Assert.Contains("attempt.SdrDownscaleDeclined = true;\n            await RemountSamePlanAsync(", page);
        Assert.Contains("keepsClaims, failedMount.Route.VideoHeight))", page);
        // The remount withdraws rav1g for the rest of the attempt, so its mount is dav1d's and a failure replans.
        var media = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Media.cs.txt"));
        Assert.Contains("attempt.Av1Decoder, attempt.Rav1gRemounted, attempt.SdrWhiteNits);", media);
        var withdrawn = Open(film: "av1 1080p", change: film => film with { Attempt = film.Attempt with { Rav1gWithdrawn = true } });
        Assert.False(withdrawn.Source!.Rav1g);
        Assert.Null(Option(withdrawn, "bale_av1_decoder"));
        Assert.Equal("1", Option(Open(film: "av1 1080p"), "bale_av1_decoder"));
        // In every build since 2026-11-26 (Rav1gReleaseTests checks the release source).
        Assert.Contains("Rav1gPolicy.RemountOnDav1d(failedMount.Rav1gRoute, failedMount.Rav1gActive,", Rav1gReleaseTests.Release("PlayerPage.cs.txt"));
    }
}
