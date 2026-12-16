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
    public void OverlayMenuLayoutMatchesReferenceOnRandomizedInputs()
    {
        var rng = new Random(20261210);
        foreach (var tokens in Platforms)
        {
            for (int i = 0; i < 300; i++)
            {
                int count = rng.Next(1, 25);
                var details = new bool[count];
                for (int j = 0; j < count; j++) details[j] = rng.Next(2) == 0;
                double[] rows = OverlayMenuLayout.RowHeights(tokens, details);
                IReadOnlyList<double> listRows = rng.Next(2) == 0 ? rows : new List<double>(rows);

                double openerBottom = rng.NextDouble() * tokens.Platform.Height;
                bool hasHeader = rng.Next(2) == 0;
                double divider = rng.Next(2) == 0 ? 0 : tokens.GapSmall;

                var refDetail = OverlayMenuLayoutReference.ForDetail(tokens, openerBottom, listRows, hasHeader, divider);
                var rustDetail = OverlayMenuLayout.ForDetail(tokens, openerBottom, listRows, hasHeader, divider);
                AssertOverlayEqual(refDetail, rustDetail, tokens, listRows, rng);

                var refCal = OverlayMenuLayoutReference.ForCalendarFilter(tokens, openerBottom, listRows, hasHeader);
                var rustCal = OverlayMenuLayout.ForCalendarFilter(tokens, openerBottom, listRows, hasHeader);
                AssertOverlayEqual(refCal, rustCal, tokens, listRows, rng);

                double cardLeft = rng.NextDouble() * tokens.Platform.Width;
                double cardTop = rng.NextDouble() * tokens.Platform.Height;
                double cardWidth = tokens.Poster.Width;
                var refCard = OverlayMenuLayoutReference.ForCard(tokens, cardLeft, cardTop, cardWidth, listRows);
                var rustCard = OverlayMenuLayout.ForCard(tokens, cardLeft, cardTop, cardWidth, listRows);
                AssertOverlayEqual(refCard, rustCard, tokens, listRows, rng);
            }
        }
    }

    private static void AssertOverlayEqual(OverlayMenuLayout expected, OverlayMenuLayout actual, LayoutTokens tokens,
        IReadOnlyList<double> rows, Random rng)
    {
        AssertBitExact(expected.Left, actual.Left, "Left");
        AssertBitExact(expected.Top, actual.Top, "Top");
        AssertBitExact(expected.Width, actual.Width, "Width");
        AssertBitExact(expected.Height, actual.Height, "Height");
        AssertBitExact(expected.RowsHeight, actual.RowsHeight, "RowsHeight");
        Assert.Equal(expected.WholeRows, actual.WholeRows);
        Assert.Equal(expected.IsCapped, actual.IsCapped);

        for (int v = 0; v < 4; v++)
        {
            int prev = rng.Next(-2, rows.Count + 2);
            int focused = rng.Next(-2, rows.Count + 2);
            var refVp = OverlayMenuLayoutReference.Viewport(expected, tokens, rows, prev, focused);
            var rustVp = actual.Viewport(tokens, rows, prev, focused);
            Assert.Equal(refVp.FirstRow, rustVp.FirstRow);
            AssertBitExact(refVp.Offset, rustVp.Offset, "Viewport.Offset");
            AssertBitExact(refVp.Height, rustVp.Height, "Viewport.Height");
            AssertBitExact(refVp.HintAbove, rustVp.HintAbove, "Viewport.HintAbove");
            AssertBitExact(refVp.HintBelow, rustVp.HintBelow, "Viewport.HintBelow");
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

    [Fact]
    public void TopBarMatchesReferenceExhaustively()
    {
        var tabs = Enum.GetValues<TopBarTab>();
        TopBarTab?[] nullableTabs = [null, .. tabs.Select(t => (TopBarTab?)t)];
        foreach (var tab in tabs)
        {
            foreach (var current in nullableTabs)
            {
                foreach (var focused in nullableTabs)
                {
                    foreach (var barFocused in new[] { false, true })
                    {
                        var expected = TopBarLayoutReference.ResolveState(tab, current, focused, barFocused);
                        var actual = TopBarTabState.Resolve(tab, current, focused, barFocused);
                        Assert.Equal(expected.Current, actual.Current);
                        Assert.Equal(expected.Expanded, actual.Expanded);
                        AssertBitExact(expected.PillOpacity, actual.PillOpacity, "PillOpacity");
                        AssertBitExact(expected.IconOpacity, actual.IconOpacity, "IconOpacity");
                    }
                }
            }
        }

        string?[] pages = [null, "", "search", "foryou", "calendar", "Search", "home", "detail"];
        LibraryTabType?[] libraries = [null, LibraryTabType.Movies, LibraryTabType.Series, LibraryTabType.Music, LibraryTabType.Audiobooks, (LibraryTabType)99];
        foreach (var page in pages)
        {
            foreach (var lib in libraries)
            {
                Assert.Equal(TopBarLayoutReference.Destination(page, lib), TopBarLayout.Destination(page, lib));
            }
        }

        double[] labelWidths = [0, 12.5, 51, 100.75, 240];
        foreach (var tokens in Platforms)
        {
            AssertBitExact(TopBarLayoutReference.IconInset(tokens), TopBarLayout.IconInset(tokens), "IconInset");
            AssertBitExact(TopBarLayoutReference.LabelLeft(tokens), TopBarLayout.LabelLeft(tokens), "LabelLeft");
            foreach (var expanded in new[] { false, true })
            {
                foreach (var lw in labelWidths)
                {
                    AssertBitExact(TopBarLayoutReference.Width(tokens, expanded, lw), TopBarLayout.Width(tokens, expanded, lw), "Width");
                    var expectedMark = TopBarLayoutReference.Mark(tokens, expanded, lw);
                    var actualMark = TopBarLayout.Mark(tokens, expanded, lw);
                    AssertBitExact(expectedMark.X, actualMark.X, "Mark.X");
                    AssertBitExact(expectedMark.Y, actualMark.Y, "Mark.Y");
                    AssertBitExact(expectedMark.Width, actualMark.Width, "Mark.Width");
                    AssertBitExact(expectedMark.Height, actualMark.Height, "Mark.Height");
                }
            }
        }
    }
}
