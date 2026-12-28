using System.Globalization;
using System.Xml.Linq;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › Playback › SDR Brightness (owner's deviation, 2026-11-24): the SDR white of the console tone map, sent as the
/// fork's bale_tonemap_white_nits (wrapper bale.77). Shares the log with the other player tests.
/// </summary>
[Collection("Player seek")]
public sealed class SdrBrightnessTests
{
    [Fact]
    public void ChoicesAreDefaultThenDimmerToBrighterInsideTheForkRange()
    {
        Assert.Equal(100, SdrBrightness.DefaultNits);
        Assert.Equal(new[] { 100, 80, 120, 150, 200, 250, 300 }, SdrBrightness.Choices);
        Assert.Equal((80, 400), (SdrBrightness.MinimumNits, SdrBrightness.MaximumNits));
        Assert.All(SdrBrightness.Choices, nits => Assert.InRange(nits, SdrBrightness.MinimumNits, SdrBrightness.MaximumNits));
        Assert.Equal(SdrBrightness.Choices.Count, SdrBrightness.Choices.Distinct().Count());
        // The memory-only debug override keeps its own copy of the fork's range (that file never names Settings).
        Assert.Equal(SdrBrightness.MinimumNits, DebugFfmpegInputTuning.MinimumSdrWhiteNits);
        Assert.Equal(SdrBrightness.MaximumNits, DebugFfmpegInputTuning.MaximumSdrWhiteNits);
    }

    [Theory]
    [InlineData(null, 100)]
    [InlineData(100, 100)]
    [InlineData(80, 80)]
    [InlineData(150, 150)]
    [InlineData(300, 300)]
    [InlineData(175, 100)]
    [InlineData(79, 100)]
    [InlineData(400, 100)]
    [InlineData(0, 100)]
    [InlineData(-150, 100)]
    public void StoredValuesOutsideTheChoicesReadAsDefault(int? stored, int expected) =>
        Assert.Equal(expected, SdrBrightness.FromStored(stored));

    /// <summary>How it is stored: native/bale-core/src/app_storage/tests/device.rs.</summary>
    [Fact]
    public void TheStoredWhiteIsOneOfTheChoicesAndDefaultAgainForAnyOther()
    {
        foreach (var nits in SdrBrightness.Choices.Reverse())
        {
            StoredSettings.SdrWhiteNits = nits;
            Assert.Equal(nits, StoredSettings.SdrWhiteNits);
        }
        StoredSettings.SdrWhiteNits = 175;
        Assert.Equal(SdrBrightness.DefaultNits, StoredSettings.SdrWhiteNits);
    }

    [Fact]
    public void AChosenIdIsStoredAsItsChoice()
    {
        // A chosen id is stored as its choice; anything else reads as Default.
        Assert.Equal(250, SdrBrightness.FromId("250"));
        Assert.Equal(80, SdrBrightness.FromId(SdrBrightness.Id(80)));
        foreach (var id in new[] { null, "", "999", "-80", "1e2", "profile" }) Assert.Equal(SdrBrightness.DefaultNits, SdrBrightness.FromId(id));
    }
}
