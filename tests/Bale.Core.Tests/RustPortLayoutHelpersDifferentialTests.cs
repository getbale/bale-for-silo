using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortLayoutHelpersDifferentialTests
{
    private static readonly LayoutTokens[] Platforms =
    [
        LayoutTokens.Xbox,
        new(LayoutPlatform.TvOs),
        new(LayoutPlatform.Roku),
    ];

    private static void AssertBitExact(double expected, double actual, string label) =>
        Assert.True(
            BitConverter.DoubleToInt64Bits(expected) == BitConverter.DoubleToInt64Bits(actual),
            $"{label}: expected {expected:R}, got {actual:R}");

    [Fact]
    public void AccentMarkMatchesReferenceOnRandomizedColors()
    {
        string?[] edgeCases =
        [
            null, "", "#", "#1", "#12", "#123", "#1234", "#12345", "#123456", "#1234567",
            "#000", "#fff", "#FFF", "#000000", "#FFFFFF", "#808080", "#112233", "#2BB3E8",
            " #123", "#123 ", "#+12", "#-12", "#XYZ", "#12G456", "112233",
        ];

        foreach (var value in edgeCases)
        {
            Assert.Equal(AccentMarkReference.Parse(value), AccentMark.Parse(value));
            Assert.Equal(AccentMarkReference.FromServerColor(value), AccentMark.FromServerColor(value));
            Assert.Equal(AccentMarkReference.TextFromServerColor(value), AccentMark.TextFromServerColor(value));
        }

        var rng = new Random(20261208);
        for (int i = 0; i < 2_000; i++)
        {
            string hex = rng.Next(3) == 0
                ? $"#{rng.Next(0x1000):X3}"
                : $"#{rng.Next(0x1000000):X6}";
            if (rng.Next(2) == 0) hex = hex.ToLowerInvariant();
            Assert.Equal(AccentMarkReference.Parse(hex), AccentMark.Parse(hex));
            Assert.Equal(AccentMarkReference.FromServerColor(hex), AccentMark.FromServerColor(hex));
            Assert.Equal(AccentMarkReference.TextFromServerColor(hex), AccentMark.TextFromServerColor(hex));
            Assert.True(1.05 / (AccentMarkReference.Luminance(AccentMark.BackdropFromServerColor(hex)) + 0.05) >= 4.5, hex);
        }
    }

    [Fact]
    public void EdgeFadeMaskMatchesReferenceOnRandomizedViewports()
    {
        var rng = new Random(20261209);
        foreach (var tokens in Platforms)
        {
            for (int i = 0; i < 300; i++)
            {
                double origin = rng.NextDouble() * 1400 - 200;
                double extent = rng.NextDouble() * 2200 - 100;

                AssertMaskEqual(EdgeFadeMaskReference.ForRow(tokens, origin, extent), EdgeFadeMask.ForRow(tokens, origin, extent), rng);
                AssertMaskEqual(EdgeFadeMaskReference.ForGrid(tokens, origin, extent, false), EdgeFadeMask.ForGrid(tokens, origin, extent, false), rng);
                AssertMaskEqual(EdgeFadeMaskReference.ForGrid(tokens, origin, extent, true), EdgeFadeMask.ForGrid(tokens, origin, extent, true), rng);

                var band = new LayoutBand(rng.NextDouble() * 300, rng.NextDouble() * 600);
                AssertMaskEqual(EdgeFadeMaskReference.ForGrid(tokens, origin, extent, band), EdgeFadeMask.ForGrid(tokens, origin, extent, band), rng);
            }
        }
    }

    private static void AssertMaskEqual(EdgeFadeMask expected, EdgeFadeMask actual, Random rng)
    {
        Assert.Equal(expected.Vertical, actual.Vertical);
        AssertBitExact(expected.Extent, actual.Extent, "Extent");
        AssertRampEqual(expected.Start, actual.Start, "Start");
        AssertRampEqual(expected.End, actual.End, "End");
        AssertBitExact(expected.OpaqueStart, actual.OpaqueStart, "OpaqueStart");
        AssertBitExact(expected.OpaqueEnd, actual.OpaqueEnd, "OpaqueEnd");

        for (int p = 0; p < 5; p++)
        {
            double pos = rng.NextDouble() * (expected.Extent + 200) - 100;
            AssertBitExact(EdgeFadeMaskReference.MaskOpacity(expected, pos), actual.Opacity(pos), "Mask.Opacity");
        }
    }

    private static void AssertRampEqual(EdgeRamp? expected, EdgeRamp? actual, string label)
    {
        Assert.Equal(expected.HasValue, actual.HasValue);
        if (expected is { } e && actual is { } a)
        {
            AssertBitExact(e.Opaque, a.Opaque, label + ".Opaque");
            AssertBitExact(e.Clear, a.Clear, label + ".Clear");
            AssertBitExact(e.BandStart, a.BandStart, label + ".BandStart");
            AssertBitExact(e.BandEnd, a.BandEnd, label + ".BandEnd");
            AssertBitExact(EdgeFadeMaskReference.RampOpacity(e.Opaque, e.Clear, e.BandStart), a.Opacity(a.BandStart), label + ".Opacity(start)");
            AssertBitExact(EdgeFadeMaskReference.RampOpacity(e.Opaque, e.Clear, e.BandEnd), a.Opacity(a.BandEnd), label + ".Opacity(end)");
        }
    }

    [Fact]
    public void AzColumnLayoutMatchesReferenceAcrossAllHighlightsAndPlatforms()
    {
        foreach (var tokens in Platforms)
        {
            for (int h = 0; h < AzColumnLayout.EntryCount; h++)
            {
                var expected = AzColumnLayoutReference.Rows(tokens, h);
                var actual = AzColumnLayout.Rows(tokens, h);
                Assert.Equal(expected.Length, actual.Length);
                for (int i = 0; i < expected.Length; i++)
                {
                    AssertBitExact(expected[i].Top, actual[i].Top, $"Az[{h}][{i}].Top");
                    AssertBitExact(expected[i].Text.Size, actual[i].Text.Size, $"Az[{h}][{i}].Size");
                    AssertBitExact(expected[i].Text.LineHeight, actual[i].Text.LineHeight, $"Az[{h}][{i}].LineHeight");
                }
            }
            Assert.Throws<ArgumentOutOfRangeException>(() => AzColumnLayout.Rows(tokens, -1));
            Assert.Throws<ArgumentOutOfRangeException>(() => AzColumnLayout.Rows(tokens, AzColumnLayout.EntryCount));
        }
    }
}
