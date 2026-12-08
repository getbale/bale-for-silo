using System.Globalization;
using System.Xml.Linq;
using Bale.Core.Browse;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public sealed class RailSlotLayoutTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";

    [Fact]
    public void CalendarPresetProducesSymmetric124x186SlotsInsideXboxSafeLines()
    {
        var calendar = RailSlotLayout.Calendar;

        Assert.Equal(960, calendar.CanvasWidth);
        Assert.Equal(48, calendar.SafeInset);
        Assert.Equal(864, calendar.SafeWidth);
        Assert.Equal(6, calendar.VisibleSlots);
        Assert.Equal(20, calendar.Gap);
        Assert.Equal(10, calendar.MinBreathing);
        Assert.Equal(124, calendar.CardWidth);
        Assert.Equal(186, calendar.CardHeight);
        Assert.Equal(10, calendar.Breathing);
        Assert.Equal(58, calendar.SideInset);
        Assert.Equal(38, calendar.TrailingInset);
        Assert.Equal(58, calendar.FrameStart);
        Assert.Equal(902, calendar.FrameEnd);
        Assert.Equal(144, calendar.Pitch);
        Assert.Equal(248, calendar.PosterPixelWidth);
        Assert.Equal(372, calendar.PosterPixelHeight);
    }

    [Theory]
    [InlineData(false, 8, 88, 132, 108)]
    [InlineData(true, 4, 196, 109, 216)]
    public void BrowsePresetsFillTheSameFrame(bool landscape, int slots, double width, double height, double pitch)
    {
        var layout = landscape ? RailSlotLayout.HomeLandscape : RailSlotLayout.HomePoster;
        Assert.Equal(slots, layout.VisibleSlots);
        Assert.Equal(20, layout.Gap);
        Assert.Equal(10, layout.Breathing);
        Assert.Equal(width, layout.CardWidth);
        Assert.Equal(height, layout.CardHeight);
        Assert.Equal(pitch, layout.Pitch);
        Assert.Equal(58, layout.FrameStart);
        Assert.Equal(902, layout.FrameEnd);
        Assert.Equal(38, layout.TrailingInset);

        var tokens = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", "Themes", "Skyline.xaml"));
        string Token(string key) => tokens.Root!.Elements().Single(e => (string?)e.Attribute(Xaml + "Key") == key).Value;
        var prefix = landscape ? "SkylineHomeLandscape" : "SkylineHomePoster";
        Assert.Equal(width.ToString(CultureInfo.InvariantCulture), Token(prefix + "Width"));
        Assert.Equal(height.ToString(CultureInfo.InvariantCulture), Token(prefix + "Height"));
        var inset = HomeRowVirtualization.RailVerticalInset;
        Assert.Equal(FormattableString.Invariant($"58,{inset},38,{inset}"), Token("SkylineBrowseSlotRailInset"));
        var (padding, margin) = CardRailMetrics.Layout(width, height, new RailInsets(58, inset, 38, inset));
        Assert.Equal(58, padding.Left);
        Assert.Equal(38, padding.Right);
        Assert.Equal(2 * inset, padding.Top + padding.Bottom + margin.Top + margin.Bottom);
    }

    [Theory]
    [InlineData("_castRail", "SkylineDetailCastRailStyle", false, 88, 6)]
    [InlineData("_episodesRail", "SkylineDetailEpisodeRailStyle", true, 109, 0)]
    [InlineData("_trailersRail", "SkylineDetailExtraRailStyle", true, 109, 0)]
    [InlineData("_similarRail", "SkylineDetailRelatedRailStyle", false, 132, 6)]
    [InlineData("_collectionsRail", "SkylineDetailRelatedRailStyle", false, 132, 6)]
    public void CompactDetailRailsExtendAndRestoreOnTheirPreset(string rail, string style, bool landscape, double height, double outset)
    {
        var layout = landscape ? RailSlotLayout.HomeLandscape : RailSlotLayout.HomePoster;
        var trailer = rail == "_trailersRail";
        Assert.Equal(58, layout.FrameStart);
        Assert.Equal(902, layout.FrameEnd);
        Assert.True(layout.FitsWithinSafeLines(trailer ? CardRailMetrics.TrailerScale : CardRailMetrics.ArtScale, outset));
        if (rail == "_castRail")
        {
            Assert.Equal(layout.CardWidth, height);
            Assert.Equal(176, layout.PosterPixelWidth);
        }
        else
        {
            Assert.Equal(layout.CardHeight, height);
        }

        var total = layout.VisibleSlots + 3;
        var end = layout.MaxOffset(total);
        Assert.Equal(end, layout.ExtentWidth(total) - layout.CanvasWidth);
        Assert.Equal(end, layout.RestoreOffset(end, total - 1, total, end));
        Assert.Equal(0, layout.ScrollOffset(0, total, end));

        string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
        Assert.Contains($"{rail} = AttachDetailRail(", Source("DetailPage.xaml.cs"));
        Assert.Contains("var rail = section.UseModelView(slots)!;", Source("DetailPage.Memory.cs"));
        var heightMember = rail == "_castRail" ? "CardWidth" : "CardHeight";
        var token = landscape ? "landscape" : "poster";
        Assert.Contains($"SlotStyle(\"{style}\", {token}, {token}.{heightMember});", Source("Services/RailSlotTokens.cs"));
        Assert.Contains("rail.PlaceAt(position", Source("DetailPage.Memory.cs"));
        Assert.Contains("rail.FocusItem(target, FocusState.Programmatic)", Source("DetailPage.Sections.cs"));
    }

    [Theory]
    [InlineData(180, 101, 20, 48, 6, 4, 200, 112)] // episodes, intentional right-edge bleed
    [InlineData(100, 100, 30, 48, 48, 6, 130, 132)] // cast
    [InlineData(235, 180, 24, 48, 48, 3, 259, 135)] // trailers, height includes captions for v1 headroom
    [InlineData(110, 165, 22, 48, 48, 6, 132, 120)] // collections, related
    public void DetailV1KeepsItsCardSizeAndPitchAndSnapsTheFinalWholeSlot_FR_8(
        double width, double height, double gap, double left, double right, int visible, double pitch, double endPadding)
    {
        var layout = RailSlotLayout.FromFixedCards(960, left, right, gap, width, height);
        Assert.Equal((width, height, pitch, visible, left, endPadding),
            (layout.CardWidth, layout.CardHeight, layout.Pitch, layout.VisibleSlots, layout.SideInset, layout.TrailingInset));
        using var rail = new RailModel(layout, visible + 2, exploreAll: false);
        Assert.Equal(2 * pitch, rail.FocusAt(visible + 1, visible - 1));
        Assert.Equal(layout.CanvasWidth + rail.Offset, rail.Extent);
    }

    [Fact]
    public void FloorToHalfKeepsEdgesOnWhole1080pPixelsAndBalancesBreathing()
    {
        // (864 - 2*10 - 4*20) / 5 = 764 / 5 = 152.8 -> floors to 152.5 epx (305 px at 1080p).
        var fiveUp = RailSlotLayout.Measure(visibleSlots: 5, gap: 20, minBreathing: 10);

        Assert.Equal(152.5, fiveUp.CardWidth);
        Assert.Equal(229, fiveUp.CardHeight); // RoundToHalf(152.5 * 1.5 = 228.75) = 229
        Assert.Equal(0, (fiveUp.CardWidth * 2) % 1);
        Assert.Equal(0, (fiveUp.CardHeight * 2) % 1);
        Assert.Equal(10.75, fiveUp.Breathing, precision: 6);
        Assert.Equal(fiveUp.FrameStart - fiveUp.SafeInset, (fiveUp.CanvasWidth - fiveUp.SafeInset) - fiveUp.FrameEnd, precision: 6);
        Assert.True(fiveUp.Breathing >= fiveUp.MinBreathing);
        Assert.True(fiveUp.FitsWithinSafeLines(CardRailMetrics.ArtScale));
    }

    [Fact]
    public void EveryXboxRailUsingTheRuleKeepsRestingCardsAndFocusGrowthInsideSafeLines()
    {
        Assert.NotEmpty(RailSlotLayout.XboxPresets);
        foreach (var layout in RailSlotLayout.XboxPresets)
        {
            Assert.True(layout.FrameStart >= layout.SafeInset);
            Assert.True(layout.FrameEnd <= layout.CanvasWidth - layout.SafeInset);
            Assert.Equal(layout.FrameStart - layout.SafeInset, (layout.CanvasWidth - layout.SafeInset) - layout.FrameEnd, precision: 6);
            Assert.True(layout.FitsWithinSafeLines(CardRailMetrics.ArtScale),
                $"Rail {layout} exceeds safe lines under {CardRailMetrics.ArtScale}x focus lift.");
            var focusOutset = layout == RailSlotLayout.Calendar ? 2.5
                : layout == RailSlotLayout.HomeLandscape ? CardRailMetrics.HomeLandscapeGlowOutset
                : CardRailMetrics.GlowOutset;
            Assert.True(layout.FitsWithinSafeLines(CardRailMetrics.ArtScale, focusOutset),
                $"Rail {layout} exceeds safe lines with its focus ring and glow.");
            Assert.Equal(0, (layout.CardWidth * 2) % 1);
            Assert.Equal(0, (layout.CardHeight * 2) % 1);
        }
    }

    [Fact]
    public void SameRuleReproducesTvosCalendarConstantsAtApples80PtInset()
    {
        // tvOS documentation test: 1920 pt canvas, SiloTheme.safePadding = 80 pt,
        // CalendarDayShelf.cardSpacing = 40 pt, 6 slots -> SiloTheme.posterCardWidth = 260 pt (130 epx).
        var tvos = RailSlotLayout.Measure(
            visibleSlots: 6,
            gap: 40,
            minBreathing: 0,
            heightOverWidth: RailSlotLayout.PosterAspectRatio,
            canvasWidth: 1920,
            safeInset: 80);

        Assert.Equal(1760, tvos.SafeWidth);
        Assert.Equal(260, tvos.CardWidth);
        Assert.Equal(390, tvos.CardHeight);
        Assert.Equal(0, tvos.Breathing);
        Assert.Equal(80, tvos.FrameStart);
        Assert.Equal(1840, tvos.FrameEnd);
    }

    [Fact]
    public void RowsOfAtMostTheVisibleSlotCountStayAtRest()
    {
        foreach (var layout in RailSlotLayout.XboxPresets)
        {
            for (var i = 0; i < layout.VisibleSlots; i++)
            {
                Assert.Equal(0, layout.ScrollOffset(i, layout.VisibleSlots, currentOffset: 0));
            }

            // A refresh can shorten a previously scrolled rail.
            Assert.Equal(0, layout.ScrollOffset(2, itemCount: 3, currentOffset: 2 * layout.Pitch));
        }
    }

    [Fact]
    public void RowOfEightWalksVisibleSlotsThenAdvancesByWholePitchAndMatchesStartAtEnd()
    {
        var layout = RailSlotLayout.Calendar;
        var pitch = layout.Pitch; // 144
        double offset = 0;

        // Forward: cards 0..5 sit in slots 1..6 with no scroll (no jump at card 6 / index 5).
        double[] expectedForward = [0, 0, 0, 0, 0, 0, pitch, 2 * pitch];
        for (var i = 0; i < 8; i++)
        {
            offset = layout.ScrollOffset(i, itemCount: 8, offset);
            Assert.Equal(expectedForward[i], offset);
            Assert.Equal(0, offset % pitch);
        }

        // At the end (offset = 288), the 6 visible cards (indices 2..7) span 58..902, identical to start.
        var visibleStart = layout.FrameStart + 2 * pitch - offset;
        var visibleEnd = layout.FrameStart + 7 * pitch + layout.CardWidth - offset;
        Assert.Equal(layout.FrameStart, visibleStart);
        Assert.Equal(layout.FrameEnd, visibleEnd);

        // Backward: cards 7..2 walk across visible slots at offset 288, then card 1 -> 144, card 0 -> 0.
        double[] expectedBackward = [2 * pitch, 2 * pitch, 2 * pitch, 2 * pitch, 2 * pitch, 2 * pitch, pitch, 0];
        for (var step = 0; step < 8; step++)
        {
            var i = 7 - step;
            offset = layout.ScrollOffset(i, itemCount: 8, offset);
            Assert.Equal(expectedBackward[step], offset);
            Assert.Equal(0, offset % pitch);
        }

        Assert.Equal(0, offset);
    }

    public static IEnumerable<object[]> XboxPresets() =>
        RailSlotLayout.XboxPresets.Select(layout => new object[] { layout.VisibleSlots });

    [Theory]
    [MemberData(nameof(XboxPresets))]
    public void RowOfTwentyWalksForwardAndBackInWholePitchStepsAndRestoresZero(int slots)
    {
        var layout = RailSlotLayout.XboxPresets.Single(layout => layout.VisibleSlots == slots);
        var pitch = layout.Pitch;
        const int count = 20;
        double offset = 0;

        // The visible slots stay at rest, then each move advances by a pitch.
        for (var i = 0; i < count; i++)
        {
            offset = layout.ScrollOffset(i, count, offset);
            var expected = i < layout.VisibleSlots ? 0 : (i - layout.VisibleSlots + 1) * pitch;
            Assert.Equal(expected, offset);
            Assert.Equal(0, offset % pitch);
        }

        var endOffset = (count - slots) * pitch;
        Assert.Equal(endOffset, offset);
        Assert.Equal(layout.FrameStart, layout.FrameStart + (count - slots) * pitch - offset);
        Assert.Equal(layout.FrameEnd, layout.FrameStart + (count - 1) * pitch + layout.CardWidth - offset);

        // Walk across the end window before scrolling back one pitch per move.
        for (var i = count - 1; i >= 0; i--)
        {
            offset = layout.ScrollOffset(i, count, offset);
            var expected = i >= count - slots ? endOffset : i * pitch;
            Assert.Equal(expected, offset);
            Assert.Equal(0, offset % pitch);
        }

        Assert.Equal(0, offset);
    }

    [Theory]
    [MemberData(nameof(XboxPresets))]
    public void ReturnPreservesTheSavedWindowAndRepositionsAMovedCardOnTheGrid(int slots)
    {
        var layout = RailSlotLayout.XboxPresets.Single(layout => layout.VisibleSlots == slots);
        var pitch = layout.Pitch;
        const int count = 20;
        var state = new RailScrollState();
        // Navigate to Detail while the rail is still between the first two slots.
        var saved = layout.SnapOffset(count, state.Begin(0, pitch, (count - slots) * pitch) ?? pitch * 0.25);
        Assert.Equal(pitch, saved);
        Assert.Equal(pitch, layout.ScrollOffset(slots, count, saved));
        Assert.Equal(2 * pitch, layout.ScrollOffset(slots + 1, count, saved));
        Assert.Equal(0, layout.ScrollOffset(0, count, saved)); // Continue Watching promoted the title.
        Assert.Equal(pitch, layout.SnapOffset(slots + 1, saved + pitch));
        Assert.Equal(0, layout.SnapOffset(slots, saved));
        state.ViewChanged(isIntermediate: false);
        Assert.False(state.IsAnimating);
    }

    [Theory]
    [MemberData(nameof(XboxPresets))]
    public void ReturnKeepsTheSavedEndOffsetWhileTheRememberedCardShowsThere(int slots)
    {
        // 0.2.882, Home: 20 cards and Explore all, focus on card 18 with the row at its end (card 14 in slot 1).
        var layout = RailSlotLayout.XboxPresets.Single(layout => layout.VisibleSlots == slots);
        const int count = 21;
        var end = layout.MaxOffset(count);
        Assert.Equal((count - slots) * layout.Pitch, end);
        for (var index = count - slots; index < count; index++)
        {
            Assert.Equal(end, layout.RestoreOffset(end, index, count, scrollableWidth: end));
        }

        // A saved offset that shows the card wins over the card's slot: it is never re-derived from it.
        Assert.Equal(end, layout.RestoreOffset(end, count - 4, count, end));
        Assert.Equal(end - layout.Pitch, layout.RestoreOffset(end - layout.Pitch, count - 4, count, end));
        // Only a moved card (Continue Watching after playback) changes it, to the nearest offset that shows it.
        Assert.Equal(0, layout.RestoreOffset(end, 0, count, end));
        Assert.Equal(5 * layout.Pitch, layout.RestoreOffset(end, 5, count, end));
        Assert.Equal(end, layout.RestoreOffset(0, count - 1, count, end));
        // No remembered card: the saved window as it was.
        Assert.Equal(end, layout.RestoreOffset(end, -1, count, end));
        // A capture taken between frames or off by layout rounding still lands on the grid.
        Assert.Equal(end, layout.RestoreOffset(end - 0.4, count - 4, count, end - 0.5));
        Assert.Equal(0, layout.RestoreOffset(-3, -1, count, end));
    }

    [Fact]
    public void ReturnKeepsItsSavedEndOffsetUntilTheRowHoldsIt()
    {
        // 0.2.882 regression: the end card's row came back three pitches short, card 18 in slot 8 with card 19 peeking.
        var layout = RailSlotLayout.HomePoster;
        var pitch = layout.Pitch;
        var saved = 13 * pitch;

        // Count known later: without Explore all (20 items) the row cannot hold 13 pitches yet; clamping now loses the end.
        Assert.Null(layout.RestoreOffset(saved, 17, itemCount: 20, scrollableWidth: 12 * pitch));
        Assert.Null(layout.RestoreOffset(saved, 17, itemCount: 0, scrollableWidth: 0));
        // All items there but the extent not measured that far yet: wait too (ChangeView would clamp short).
        Assert.Null(layout.RestoreOffset(saved, 17, itemCount: 21, scrollableWidth: 0));
        Assert.Null(layout.RestoreOffset(saved, 17, itemCount: 21, scrollableWidth: 12 * pitch));
        // Then the exact saved offset, card 18 in slot 5.
        Assert.Equal(saved, layout.RestoreOffset(saved, 17, itemCount: 21, scrollableWidth: saved));
        Assert.Equal(saved, layout.RestoreOffset(saved, 17, itemCount: 21, scrollableWidth: saved - 0.5));
        // A refresh really shortened the row: forced, it ends on the new end with the card still shown.
        Assert.Equal(10 * pitch, layout.RestoreOffset(saved, 17, itemCount: 18, scrollableWidth: 10 * pitch, force: true));
        Assert.Equal(10 * pitch, layout.RestoreOffset(saved, -1, itemCount: 18, scrollableWidth: 10 * pitch, force: true));
        Assert.Equal(0, layout.RestoreOffset(saved, 3, itemCount: 8, scrollableWidth: 0, force: true));
        // Forced before the extent is measured, the target stands (the rail keeps asking for it until it shows).
        Assert.Equal(saved, layout.RestoreOffset(saved, 17, itemCount: 21, scrollableWidth: 0, force: true));
    }

    [Theory]
    [MemberData(nameof(XboxPresets))]
    public void ARailsExtentPutsItsLastCardOnTheRestingGridAtTheEndOffset(int slots)
    {
        var layout = RailSlotLayout.XboxPresets.Single(layout => layout.VisibleSlots == slots);
        for (var count = slots; count <= slots + 20; count++)
        {
            // Each container carries its trailing gap, so the extent is side inset + a pitch per item + trailing inset...
            Assert.Equal(layout.SideInset + count * layout.Pitch + layout.TrailingInset, layout.ExtentWidth(count));
            // ...whose scrollable width is exactly the end offset, where the last card ends on the frame's end (and the
            // first visible card starts on its start), with the same 58 epx left after it as before the first at rest.
            var end = layout.MaxOffset(count);
            Assert.Equal(end, layout.ExtentWidth(count) - layout.CanvasWidth);
            Assert.Equal(layout.FrameEnd, layout.FrameStart + (count - 1) * layout.Pitch + layout.CardWidth - end);
            Assert.Equal(layout.FrameStart, layout.FrameStart + (count - slots) * layout.Pitch - end);
            Assert.Equal(layout.SideInset, layout.CanvasWidth - layout.FrameEnd);
        }

        // 21 posters (20 cards and Explore all): 58 + 21 × 108 + 38 = 2364 epx, 13 pitches = 1404 to scroll. A sum without
        // the last container's 20 epx gap (2344) would end the row 20 epx short of the grid.
        Assert.Equal(2364, RailSlotLayout.HomePoster.ExtentWidth(21));
        Assert.Equal(13 * RailSlotLayout.HomePoster.Pitch, RailSlotLayout.HomePoster.ExtentWidth(21) - RailSlotLayout.XboxCanvasWidth);
    }

    [Fact]
    public void HomeV2EndSlotRequiresTheTrailingInsetAfterReturn()
    {
        var tokens = Bale.Core.Layout.LayoutTokens.Xbox;
        var layout = RailSlotLayout.FromTokens(tokens, tokens.Poster);
        const int count = 21;
        var extent = layout.ExtentWidth(count);
        var offset = layout.ScrollOffset(count - 1, count, 12 * layout.Pitch);

        Assert.Equal(2370.5, extent);
        Assert.Equal(1410.5, offset);
        Assert.Equal(38, layout.TrailingInset);
        Assert.Null(layout.RestoreOffset(offset, count - 1, count, extent - layout.CanvasWidth - layout.TrailingInset));
        Assert.Equal(offset, layout.RestoreOffset(offset, count - 1, count, extent - layout.CanvasWidth));
    }

    [Theory]
    [InlineData(144)]
    [InlineData(288)]
    [InlineData(2016)]
    [InlineData(58)] // Drifted offset still snaps cleanly back to 0 on index 0.
    public void ReturningToIndexZeroAlwaysRestoresOffsetZero(double currentOffset)
    {
        Assert.Equal(0, RailSlotLayout.Calendar.ScrollOffset(itemIndex: 0, itemCount: 20, currentOffset));
    }

    [Fact]
    public void OnLaunchedPublishesComputedRailTokensBeforeNavigation()
    {
        // OnLaunched publishes RailSlotTokens without touching App() or mutating Source-loaded dictionaries.
        var appSource = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "App.xaml.cs"));
        var onLaunched = appSource[appSource.IndexOf("protected override void OnLaunched(", StringComparison.Ordinal)..];
        var tokensAt = onLaunched.IndexOf("RailSlotTokens.Apply(() => Resources);", StringComparison.Ordinal);
        var navigateAt = onLaunched.IndexOf("frame.Navigate(typeof(MainPage)", StringComparison.Ordinal);
        Assert.True(tokensAt >= 0 && tokensAt < navigateAt);

        var tokensSource = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services", "RailSlotTokens.cs"));
        Assert.Contains("new ResourceDictionary", tokensSource);
        Assert.DoesNotMatch(@"\bSource\s*=|MergedDictionaries\s*\[|resources\[[^\]]+\]\s*=", tokensSource);
        Assert.Contains("resources.MergedDictionaries.Add(overlay);", tokensSource);
    }
}
