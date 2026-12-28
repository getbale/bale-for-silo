using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public sealed class Rav1gPolicyTests
{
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
}
