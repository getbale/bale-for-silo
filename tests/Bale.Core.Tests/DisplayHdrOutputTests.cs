using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Graphics.Display;
using Windows.Graphics.Display.Core;

namespace Bale.Core.Tests;

// Asserts exact Log.Messages and swaps the static HDMI stubs: other classes log through the same static
// stub in parallel, which once added a stray line to Assert.Single. Run alone, after the parallel tests.
[CollectionDefinition("Display HDR", DisableParallelization = true)]
public sealed class DisplayHdrCollection;

[Collection("Display HDR")]
public class DisplayHdrOutputTests : IDisposable
{
    private readonly HdmiDisplayInformation _hdmi = new();
    private readonly HdmiDisplayMode _hdr = new() { IsSmpte2084Supported = true, Is2086MetadataSupported = true };

    public DisplayHdrOutputTests()
    {
        HdmiDisplayInformation.ForCurrentView = () => _hdmi;
        _hdmi.ReadModes = () => [new(), _hdr];
        Log.Messages.Clear();
    }

    public void Dispose()
    {
        HdmiDisplayInformation.ForCurrentView = () => null;
        DisplayInformation.ReadColor = () => new();
        Log.Messages.Clear();
    }

    [Fact]
    public async Task SwitchUsesAnEnumeratedPqModeAndRestoreIsIdempotent()
    {
        var output = new DisplayHdrOutput();
        Assert.True(await output.TryEnableHdr10Async());
        Assert.Same(_hdr, _hdmi.RequestedMode);
        Assert.Equal(HdmiDisplayHdrOption.Eotf2084, _hdmi.RequestedOption);
        await output.RestoreAsync();
        await output.RestoreAsync();
        Assert.Equal(1, _hdmi.Switches);
        Assert.Equal(1, _hdmi.Restores);
        Assert.Equal(new[] { "display HDR: switched=True", "display HDR: restored=True" }, Log.Messages);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task FalseOrThrowingSwitchStillRetainsRestoreAuthority(bool throws)
    {
        _hdmi.Switch = () => throws ? throw new InvalidOperationException("private diagnostic") : Task.FromResult(false);
        var output = new DisplayHdrOutput();
        Assert.False(await output.TryEnableHdr10Async());
        await output.RestoreAsync();
        Assert.Equal(1, _hdmi.Restores);
        Assert.Equal(new[] { "display HDR: switched=False", "display HDR: restored=True" }, Log.Messages);
    }

    [Fact]
    public async Task MountRechecksModesRatherThanUsingAStaleStartSnapshot()
    {
        // The display takes HDR10 when the film starts, and no longer when it opens.
        var output = new DisplayHdrOutput();
        Assert.True(await output.TryEnableHdr10Async());
        await output.RestoreAsync();
        _hdmi.ReadModes = () => [new(), new() { IsSmpte2084Supported = true, StereoEnabled = true }];
        Assert.False(await output.TryEnableHdr10Async());
        await output.RestoreAsync();
        Assert.Equal(1, _hdmi.Switches);
        Assert.Equal(1, _hdmi.Restores);
    }

    [Fact]
    public async Task FailedRestoreCanBeRetriedDuringTheNextTeardown()
    {
        var output = new DisplayHdrOutput();
        Assert.True(await output.TryEnableHdr10Async());
        _hdmi.Restore = () => throw new InvalidOperationException("private diagnostic");
        await output.RestoreAsync();
        _hdmi.Restore = () => Task.CompletedTask;
        await output.RestoreAsync();
        await output.RestoreAsync();
        Assert.Equal(2, _hdmi.Restores);
        Assert.Equal(new[] { "display HDR: switched=True", "display HDR: restored=False", "display HDR: restored=True" }, Log.Messages);
    }

    [Fact]
    public async Task ContentMatchUsesOneSdrRequestAndTheExistingRestoreAuthority()
    {
        var movie = new HdmiDisplayMode { RefreshRate = 23.976 };
        _hdmi.ReadModes = () => [new(), movie];
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, 23.976));
        Assert.Same(movie, _hdmi.RequestedMode);
        Assert.Equal(HdmiDisplayHdrOption.None, _hdmi.RequestedOption);
        Assert.Equal("display match: content=23.976 1920x1080 picked=1920x1080@23.976 switched=True", Assert.Single(Log.Messages));
        await output.RestoreAsync();
        await output.RestoreAsync();
        Assert.Equal(1, _hdmi.Switches);
        Assert.Equal(1, _hdmi.Restores);
    }

    [Fact]
    public async Task HdrAndRefreshMatchingShareOnePqRequest()
    {
        var pq = new HdmiDisplayMode { RefreshRate = 24, IsSmpte2084Supported = true };
        _hdmi.ReadModes = () => [new() { RefreshRate = 23.976 }, _hdr, pq];
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, 23.976, hdr: true));
        Assert.Same(pq, _hdmi.RequestedMode);
        Assert.Equal(HdmiDisplayHdrOption.Eotf2084, _hdmi.RequestedOption);
        Assert.Equal(1, _hdmi.Switches);
        await output.RestoreAsync();
        Assert.Equal(1, _hdmi.Restores);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task SameTransportSkipsOnlyWhenRequiredHdrIsAlreadyActive(bool activeHdr)
    {
        _hdmi.Current = _hdr;
        DisplayInformation.ReadColor = () => new() { CurrentAdvancedColorKind = activeHdr
            ? AdvancedColorKind.HighDynamicRange : AdvancedColorKind.StandardDynamicRange };
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, 60, hdr: true));
        Assert.Equal(activeHdr ? 0 : 1, _hdmi.Switches);
        await output.RestoreAsync();
        Assert.Equal(activeHdr ? 0 : 1, _hdmi.Restores);
    }

    [Fact]
    public async Task MatchingCurrentSdrModeNeedsNeitherSwitchNorRestore()
    {
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, 60));
        await output.RestoreAsync();
        Assert.Equal(0, _hdmi.Switches);
        Assert.Equal(0, _hdmi.Restores);
        Assert.Equal("display match: content=60 1920x1080 picked=1920x1080@60 switched=False", Assert.Single(Log.Messages));
    }

    [Fact]
    public async Task SuccessfulSignaturesAreCoalescedUntilRestoreAndIncludeHdr()
    {
        var sdr = new HdmiDisplayMode { RefreshRate = 24 };
        var hdr = new HdmiDisplayMode { RefreshRate = 24, IsSmpte2084Supported = true };
        _hdmi.ReadModes = () => [sdr, hdr];
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, 24));
        Assert.True(await Match(output, 24.0004));
        Assert.Equal(1, _hdmi.Switches);
        Assert.Single(Log.Messages);
        Assert.True(await Match(output, 24, hdr: true));
        Assert.Equal(2, _hdmi.Switches);
        Assert.Equal(HdmiDisplayHdrOption.Eotf2084, _hdmi.RequestedOption);
        await output.RestoreAsync();
        Assert.True(await Match(output, 24, hdr: true));
        Assert.Equal(3, _hdmi.Switches);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task FailedMatchIsNotCachedAndRetainsAuthorityAcrossAFailedRestore(bool throws)
    {
        _hdmi.ReadModes = () => [new() { RefreshRate = 24 }];
        _hdmi.Switch = () => throws ? throw new InvalidOperationException("private diagnostic") : Task.FromResult(false);
        var output = new DisplayHdrOutput();
        Assert.False(await Match(output, 24));
        Assert.False(await Match(output, 24));
        Assert.Equal(2, _hdmi.Switches);
        _hdmi.Restore = () => throw new InvalidOperationException("private diagnostic");
        await output.RestoreAsync();
        _hdmi.Restore = () => Task.CompletedTask;
        await output.RestoreAsync();
        await output.RestoreAsync();
        Assert.Equal(2, _hdmi.Restores);
        Assert.DoesNotContain(Log.Messages, message => message.Contains("private diagnostic", StringComparison.Ordinal));
    }

    [Fact]
    public async Task AFailedNewSignatureInvalidatesThePreviouslyAppliedSignature()
    {
        _hdmi.ReadModes = () => [new() { RefreshRate = 24 }, new() { RefreshRate = 50 }];
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, 24));
        _hdmi.Switch = () => Task.FromResult(false);
        Assert.False(await Match(output, 25));
        _hdmi.Switch = () => Task.FromResult(true);
        Assert.True(await Match(output, 24));
        Assert.Equal(3, _hdmi.Switches);
    }

    [Fact]
    public async Task MissingPqModeFailsHdrMatchingWithoutAnSdrRequest()
    {
        _hdmi.ReadModes = () => [new() { RefreshRate = 24 }];
        var output = new DisplayHdrOutput();
        Assert.False(await Match(output, 24, hdr: true));
        Assert.Equal(0, _hdmi.Switches);
        Assert.Contains("picked=none switched=False", Assert.Single(Log.Messages));
    }

    [Theory]
    [InlineData(null)]
    [InlineData(0.0)]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    public async Task UnknownFrameRateSkipsMatchingButKeepsHdrNegotiation(double? fps)
    {
        var output = new DisplayHdrOutput();
        Assert.True(await Match(output, fps));
        Assert.Equal(0, _hdmi.Switches);
        Assert.Equal("display match: skipped (unknown frame rate)", Assert.Single(Log.Messages));
        Assert.True(await Match(output, fps, hdr: true));
        Assert.Equal(1, _hdmi.Switches);
        Assert.Equal(HdmiDisplayHdrOption.Eotf2084, _hdmi.RequestedOption);
    }

    [Fact]
    public async Task MissingDimensionsSkipInsteadOfPickingAnArbitraryResolution()
    {
        Assert.True(await new DisplayHdrOutput().TryMatchContentAsync(hdr10: false, 24, width: null, height: 1080));
        Assert.Equal(0, _hdmi.Switches);
        Assert.Equal("display match: skipped (unknown video size)", Assert.Single(Log.Messages));
    }

    /// <summary>A film of 1920×1080, as the player asks for it.</summary>
    private static Task<bool> Match(DisplayHdrOutput output, double? fps, bool hdr = false) =>
        output.TryMatchContentAsync(hdr, fps, 1920, 1080);
}
