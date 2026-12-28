using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › Playback › SDR Brightness (owner's deviation, 2026-11-24): the SDR white of the console tone map, sent as the
/// fork's bale_tonemap_white_nits (wrapper bale.77). Shares the log with the other player tests.
/// </summary>
[Collection("Player seek")]
public sealed class SdrBrightnessTests
{
    /// <summary>The fork rejects more than 400 and treats 1-79 as 80. The choices are native/bale-core/src/app_storage/device.rs's.</summary>
    [Fact]
    public void TheDebugOverrideStaysInTheForksRange() =>
        Assert.Equal((80, 400), (DebugFfmpegInputTuning.MinimumSdrWhiteNits, DebugFfmpegInputTuning.MaximumSdrWhiteNits));
}
