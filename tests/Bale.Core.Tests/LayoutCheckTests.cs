using Bale.Core.Layout;

namespace Bale.Core.Tests;

public sealed class LayoutCheckTests
{
    private static readonly LayoutTokens Tokens = LayoutTokens.Xbox;

    [Theory]
    [InlineData(LayoutCheckPage.Home, LayoutCardShape.Poster)]
    [InlineData(LayoutCheckPage.Library, LayoutCardShape.Wide)]
    [InlineData(LayoutCheckPage.ForYou, LayoutCardShape.Poster)]
    [InlineData(LayoutCheckPage.DetailMovie, LayoutCardShape.Cast)]
    [InlineData(LayoutCheckPage.DetailSeries, LayoutCardShape.Wide)]
    public void SpecPositionsPass(LayoutCheckPage page, LayoutCardShape shape)
    {
        var result = LayoutCheck.Run(Tokens, page, shape, Screen(page, shape));

        Assert.True(result.Pass, result.Format());
        Assert.Contains("result: PASS", result.Format());
    }

    [Fact]
    public void XboxExpectationsAreTheBriefNumbers()
    {
        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, LayoutCardShape.Poster,
            Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster));

        Assert.Equal(72.5, Expected(result, "logo slot", "top"));
        Assert.Equal(66, Expected(result, "logo slot", "height"));
        Assert.Equal(154.5, Expected(result, "metadata", "top"));
        Assert.Equal(178.5, Expected(result, "synopsis", "top"));
        Assert.Equal(32, Expected(result, "synopsis", "height"));
        Assert.Equal(218.5, Expected(result, "details line", "top"));
        Assert.Equal(250.5, Expected(result, "action row", "top"));
        Assert.Equal(40, Expected(result, "action row", "height"));
        Assert.Equal(314.5, Expected(result, "first row", "top"));
        Assert.Equal(54, Expected(result, "card 1", "slot left"));
        Assert.Equal(162.5, Expected(result, "card 2", "slot left"));
        Assert.Equal(92.5, Expected(result, "card 1", "slot width"));
        Assert.Equal(138.5, Expected(result, "card 1", "art height"));
        Assert.Equal(350.5, Expected(result, "card 1", "art top"));
        Assert.Equal(40, Expected(result, "button Play", "height"));
        Assert.Equal(540, Expected(result, "next section Similar", "top"));
    }

    [Fact]
    public void SeriesCardsStartBelowTheSeasonTabs()
    {
        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailSeries, LayoutCardShape.Wide,
            Screen(LayoutCheckPage.DetailSeries, LayoutCardShape.Wide));

        Assert.Equal(314.5, Expected(result, "season tabs", "top"));
        Assert.Equal(28, Expected(result, "season tabs", "height"));
        Assert.Equal(358.5, Expected(result, "card 1", "art top"));
        Assert.Equal(271, Expected(result, "card 2", "slot left"));
    }

    [Fact]
    public void OffsetInfoBoxElementFails()
    {
        var elements = Replace(Screen(LayoutCheckPage.Home, LayoutCardShape.Poster), LayoutPart.Metadata,
            box => box with { Y = box.Y + 1.5 });

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.False(result.Pass);
        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal(("metadata", "top", 154.5, 156.0), (row.Element, row.Measure, row.Expected, row.Actual!.Value));
        Assert.Contains("FAIL  metadata", result.Format());
        Assert.Contains("156 != 154.5 (+1.5)", result.Format());
        Assert.EndsWith("result: FAIL (1 of " + result.Rows.Count + " checks failed)\n", result.Format());
    }

    [Fact]
    public void DeviationWithinToleranceIsAccepted()
    {
        var elements = Replace(Screen(LayoutCheckPage.Home, LayoutCardShape.Poster), LayoutPart.FirstRow,
            box => box with { Y = box.Y + 0.5 });

        Assert.True(LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements).Pass);
        Assert.False(LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements, tolerance: 0).Pass);
    }

    [Fact]
    public void MisplacedCardSlotFails()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Wide).ToList();
        var third = elements.Select((element, index) => (element, index))
            .Where(pair => pair.element.Part == LayoutPart.Card).ElementAt(2).index;
        elements[third] = elements[third] with { Bounds = elements[third].Bounds with { X = 490 } };

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Wide, elements);

        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal(("card 3", "slot left", 488.0), (row.Element, row.Measure, row.Expected));
    }

    [Fact]
    public void WrongCardHeightFails()
    {
        var elements = Replace(Screen(LayoutCheckPage.Home, LayoutCardShape.Poster), LayoutPart.CardArt,
            box => box with { Height = 132 });

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.Contains(result.Rows, row => !row.Pass && row.Element == "card 1" && row.Measure == "art height");
    }

    [Fact]
    public void TextPastTheContentEdgeFails()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster)
            .Append(Text("Top bar", 860, 30, 50))
            .Append(Text("Left", 50, 100, 20));

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements.ToList());

        Assert.Equal(2, result.Failures);
        Assert.Contains(result.Rows, row => !row.Pass && row.Element == "text \"Top bar\"" && row.Measure == "right edge"
            && row.Actual == 910);
        Assert.Contains(result.Rows, row => !row.Pass && row.Element == "text \"Left\"" && row.Measure == "left edge");
    }

    [Fact]
    public void FadedNextCardAndItsCaptionAreExempt()
    {
        var slots = Tokens.Poster;
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster).ToList();
        var next = slots.LeftPositions[0] + slots.Count * slots.Pitch;
        var artTop = Tokens.FirstRowLine + Tokens.Heading.LineHeight + Tokens.GapMedium;
        elements.Add(new(LayoutPart.Card, "card 9", new(next, artTop - Tokens.FocusReach, slots.Width, 180)));
        elements.Add(new(LayoutPart.CardArt, "card 9", new(next, artTop, slots.Width, slots.Height)));
        elements.Add(Text("Next caption", next, artTop + slots.Height + Tokens.GapSmall, slots.Width));

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.True(result.Pass, result.Format());
        Assert.Contains(result.Rows, row => row.Element == "card 9 (next)" && row.Measure == "slot left" && row.Expected == 922);
        Assert.Contains(result.Notes, note => note.Contains("faded edge cards skipped", StringComparison.Ordinal));
    }

    [Fact]
    public void FadedPreviousCaptionOnAScrolledRowIsExempt()
    {
        var slots = Tokens.Poster;
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster).ToList();
        var previous = slots.LeftPositions[0] - slots.Pitch;
        var artTop = Tokens.FirstRowLine + Tokens.Heading.LineHeight + Tokens.GapMedium;
        elements.Add(Text("Previous caption", previous, artTop + slots.Height + Tokens.GapSmall, slots.Width));

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.True(result.Pass, result.Format());
        Assert.Contains(result.Notes, note => note.Contains("faded edge cards skipped", StringComparison.Ordinal));
    }

    [Fact]
    public void FocusRingOutsideTheSafeAreaFails()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster).ToList();
        elements.Add(new(LayoutPart.FocusRing, "card", new(46, 340, 104.5, 150.5)));

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal(("left", 48.0, 46.0), (row.Measure, row.Expected, row.Actual!.Value));
    }

    [Fact]
    public void FocusRingOnTheSafeEdgePasses()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster).ToList();
        var reach = Tokens.FocusReach;
        elements.Add(new(LayoutPart.FocusRing, "card", new(54 - reach, 350.5 - reach, 92.5 + 2 * reach, 138.5 + 2 * reach)));

        Assert.True(LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements).Pass);
    }

    [Fact]
    public void LabelOffItsButtonCentreLineFails()
    {
        var elements = Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster).ToList();
        var label = elements.FindIndex(element => element.Part == LayoutPart.ButtonLabel && element.Name == "Watchlist");
        elements[label] = elements[label] with { Baseline = elements[label].Baseline + 1.5 };

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, LayoutCardShape.Poster, elements);

        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal(("button Watchlist", "label centre", LayoutCheck.CentreTolerance), (row.Element, row.Measure, row.Tolerance));
    }

    [Fact]
    public void CentreLinesAllowOneEpx()
    {
        var elements = Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster).ToList();
        var icon = elements.FindIndex(element => element.Part == LayoutPart.ButtonIcon && element.Name == "Play");
        elements[icon] = elements[icon] with { Bounds = elements[icon].Bounds with { Y = elements[icon].Bounds.Y + 1 } };

        Assert.True(LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, LayoutCardShape.Poster, elements).Pass);
    }

    [Fact]
    public void LabelWithoutBaselineUsesTheInterAscender()
    {
        var elements = Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster)
            .Select(element => element.Part == LayoutPart.ButtonLabel ? element with { Baseline = null } : element).ToList();

        Assert.True(LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, LayoutCardShape.Poster, elements).Pass);
    }

    [Fact]
    public void WrongButtonHeightFails()
    {
        var elements = Replace(Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster), LayoutPart.Button,
            box => box with { Height = 44 });

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, LayoutCardShape.Poster, elements);

        Assert.Contains(result.Rows, row => !row.Pass && row.Element == "button Play" && row.Measure == "height");
    }

    [Fact]
    public void FollowingSectionAboveTheCanvasBottomFails()
    {
        var elements = Replace(Screen(LayoutCheckPage.DetailSeries, LayoutCardShape.Wide), LayoutPart.FollowingSection,
            box => box with { Y = 531.5 });

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailSeries, LayoutCardShape.Wide, elements);

        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal(("top", LayoutComparison.AtLeast, 540.0), (row.Measure, row.Comparison, row.Expected));
        Assert.Contains("531.5 >= 540", result.Format());
    }

    [Fact]
    public void MissingRequiredElementFails()
    {
        var elements = Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster)
            .Where(element => element.Part != LayoutPart.ActionRow).ToList();

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, LayoutCardShape.Poster, elements);

        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal("action row", row.Element);
        Assert.Null(row.Actual);
        Assert.Contains("MISS  action row", result.Format());
    }

    [Fact]
    public void MissingSynopsisIsANoteNotAFailure()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster)
            .Where(element => element.Part != LayoutPart.Synopsis).ToList();

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.True(result.Pass);
        Assert.Contains("synopsis not shown; its band is not checked", result.Notes);
    }

    [Fact]
    public void LandingNeedsNoActionRow()
    {
        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Library, LayoutCardShape.Poster,
            Screen(LayoutCheckPage.Library, LayoutCardShape.Poster));

        Assert.DoesNotContain(result.Rows, row => row.Element.StartsWith("button", StringComparison.Ordinal)
            || row.Element == "action row");
    }

    [Fact]
    public void FirstSectionWithoutCardsSkipsTheSlots()
    {
        var elements = Screen(LayoutCheckPage.DetailMovie, LayoutCardShape.Poster)
            .Where(element => element.Part is not (LayoutPart.Card or LayoutPart.CardArt)).ToList();

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.DetailMovie, null, elements);

        Assert.True(result.Pass, result.Format());
        Assert.Contains("first row has no cards; card slots are not checked", result.Notes);
    }

    [Fact]
    public void CardArtPairsWithItsCardByName()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster)
            .Where(element => !(element.Part == LayoutPart.CardArt && element.Name == "card 2")).ToList();

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        var row = Assert.Single(result.Rows, row => !row.Pass);
        Assert.Equal(("card 2", "art top"), (row.Element, row.Measure));
        Assert.Null(row.Actual);
    }

    [Fact]
    public void MissingCardsFailWhenTheRowHasAShape()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster)
            .Where(element => element.Part is not (LayoutPart.Card or LayoutPart.CardArt)).ToList();

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.Contains(result.Rows, row => row.Element == "card 1" && row.Actual is null);
    }

    [Fact]
    public void ElementsOffTheCanvasAreIgnored()
    {
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster).Append(Text("Off screen", 1200, 400, 80));

        Assert.True(LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements.ToList()).Pass);
    }

    [Fact]
    public void FocusedRowOnTheLineIsTheFirstRowNotTheFirstInTreeOrder()
    {
        // Home moved down to its third row: a wide row scrolled above the viewport, a poster row clipped behind the hero,
        // the focused row on the first-row line, and the next row at the canvas bottom.
        LayoutRowCandidate[] rows =
        [
            new("Continue Watching", -136.5, Visible: false, HasFocus: false),
            new("Recently Added", 125, Visible: false, HasFocus: false),
            new("Trending Today", 314.5, Visible: true, HasFocus: true),
            new("Popular", 540, Visible: false, HasFocus: false),
        ];

        Assert.Equal(new LayoutRowPick(2, 3), LayoutCheck.PickRows(Tokens, rows));
    }

    [Fact]
    public void WithoutFocusTheVisibleRowNearestTheLineIsTheFirstRow()
    {
        LayoutRowCandidate[] rows =
        [
            new("Above", 89, Visible: false, HasFocus: false),
            new("Cast & Crew", 314.5, Visible: true, HasFocus: false),
            new("Trailers & More", 540, Visible: false, HasFocus: false),
        ];

        Assert.Equal(new LayoutRowPick(1, 2), LayoutCheck.PickRows(Tokens, rows));
    }

    [Fact]
    public void FocusInAHiddenRowDoesNotPickIt()
    {
        LayoutRowCandidate[] rows =
        [
            new("Above", -136.5, Visible: false, HasFocus: true),
            new("On the line", 314.5, Visible: true, HasFocus: false),
        ];

        Assert.Equal(new LayoutRowPick(1, -1), LayoutCheck.PickRows(Tokens, rows));
    }

    [Fact]
    public void FollowingSectionIsTheNearestBelowByPosition()
    {
        // Tree order differs from screen order; the following section is chosen by its top.
        LayoutRowCandidate[] rows =
        [
            new("Far below", 765.5, Visible: false, HasFocus: false),
            new("First", 314.5, Visible: true, HasFocus: false),
            new("Above", 89, Visible: false, HasFocus: false),
            new("Next", 540, Visible: false, HasFocus: false),
        ];

        Assert.Equal(new LayoutRowPick(1, 3), LayoutCheck.PickRows(Tokens, rows));
        Assert.Equal(3, LayoutCheck.FollowingRow(rows, 314.5));
        Assert.Equal(-1, LayoutCheck.FollowingRow(rows, 765.5));
    }

    [Fact]
    public void NoVisibleRowPicksNothing() =>
        Assert.Equal(new LayoutRowPick(-1, -1),
            LayoutCheck.PickRows(Tokens, [new("Above", -136.5, Visible: false, HasFocus: false)]));

    [Fact]
    public void ElementsAboveTheSafeTopOrBelowTheCanvasAreNotOnScreen()
    {
        // The rows above the focused one keep their bounds above the viewport; the next one starts at the canvas bottom.
        var elements = Screen(LayoutCheckPage.Home, LayoutCardShape.Poster)
            .Append(new(LayoutPart.Card, "above", new(30, -106.5, 201, 119)))
            .Append(Text("Caption above the viewport", 20, -80, 400))
            .Append(Text("Heading at the safe top", 10, 7, 300))
            .Append(Text("Next row heading", 20, 540, 300))
            .Append(new(LayoutPart.FocusRing, "above", new(20, -120, 220, 140)))
            .ToList();

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.True(result.Pass, result.Format());
    }

    [Fact]
    public void FollowingSectionBelowTheCanvasIsStillChecked()
    {
        var elements = Replace(Screen(LayoutCheckPage.Home, LayoutCardShape.Poster), LayoutPart.FollowingSection,
            box => box with { Y = 565.5 });

        var result = LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, elements);

        Assert.True(result.Pass, result.Format());
        Assert.Contains(result.Rows, row => row.Element == "next section Row 2" && row.Actual == 565.5);
    }

    [Theory]
    [InlineData("home", LayoutCheckPage.Home)]
    [InlineData("library", LayoutCheckPage.Library)]
    [InlineData("foryou", LayoutCheckPage.ForYou)]
    [InlineData("detail-movie", LayoutCheckPage.DetailMovie)]
    [InlineData("detail-series", LayoutCheckPage.DetailSeries)]
    [InlineData("grid", LayoutCheckPage.Grid)]
    public void PageNamesRoundTrip(string name, LayoutCheckPage page)
    {
        Assert.True(LayoutCheck.TryParsePage(name, out var parsed));
        Assert.Equal(page, parsed);
        Assert.Equal(name, LayoutCheck.PageName(page));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("auto")]
    [InlineData("Home")]
    public void UnknownPageNamesAreRejected(string? name) => Assert.False(LayoutCheck.TryParsePage(name, out _));

    [Theory]
    [InlineData(-0.5)]
    [InlineData(4.5)]
    [InlineData(double.NaN)]
    public void ToleranceOutsideItsRangeIsRejected(double tolerance) =>
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            LayoutCheck.Run(Tokens, LayoutCheckPage.Home, LayoutCardShape.Poster, [], tolerance));

    [Fact]
    public void DebugScriptAndDocsNameTheCommand()
    {
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        Assert.Contains("#   scripts/bale-debug.sh layout-check [page=", script);
        Assert.Contains("page=(auto|home|library|foryou|detail-movie|detail-series|grid)", script);
    }

    [Fact]
    public void DebugServerRoutesTheCheckThroughCore()
    {
        var server = Source("Services/DebugServer.cs");
        var check = Source("Services/DebugServer.LayoutCheck.cs");
        Assert.Contains("case (\"GET\", \"/layout-check\"):", server);
        Assert.Contains("\"/layout-check\" or", server); // duplicate query keys are refused
        Assert.Contains("Check.Run(LayoutV2.Tokens, parts.Page, parts.Shape, elements, tolerance)", check);
        // The v2 button ring is named, so the visible one is measured.
        Assert.Contains("Name = \"ButtonFocusRing\"", Source("Services/LayoutV2.cs"));
        Assert.Contains("\"ButtonFocusRing\"]", check);
    }

    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));

    private static double Expected(LayoutCheckResult result, string element, string measure) =>
        Assert.Single(result.Rows, row => row.Element == element && row.Measure == measure).Expected;

    private static List<LayoutElement> Replace(IEnumerable<LayoutElement> elements, LayoutPart part,
        Func<LayoutBox, LayoutBox> change)
    {
        var list = elements.ToList();
        var index = list.FindIndex(element => element.Part == part);
        list[index] = list[index] with { Bounds = change(list[index].Bounds) };
        return list;
    }

    private static LayoutElement Text(string text, double x, double y, double width) =>
        new(LayoutPart.Text, text, new(x, y, width, Tokens.Body.LineHeight));

    /// <summary>A resting first screen built from the tokens, as the console should measure it.</summary>
    private static List<LayoutElement> Screen(LayoutCheckPage page, LayoutCardShape shape) => ScreenElements(page, shape).ToList();

    private static IEnumerable<LayoutElement> ScreenElements(LayoutCheckPage page, LayoutCardShape shape)
    {
        var t = Tokens;
        var info = t.InfoBox;
        var left = t.ContentLeft;
        var detail = page is LayoutCheckPage.DetailMovie or LayoutCheckPage.DetailSeries;
        var series = page == LayoutCheckPage.DetailSeries;
        yield return new(LayoutPart.LogoSlot, "TitleSlot", new(left, info.Logo.Top, t.LogoMaxWidth, info.Logo.Height));
        yield return new(LayoutPart.Metadata, "MetadataRow", new(left, info.Metadata.Top, t.ContentWidth, info.Metadata.Height));
        yield return new(LayoutPart.Synopsis, "SynopsisButton", new(left, info.Synopsis.Top, info.SynopsisWidth, info.Synopsis.Height));
        yield return new(LayoutPart.Details, "CreditLine", new(left, info.Details.Top, t.ContentWidth, info.Details.Height));
        yield return Text("PG-13 | 2h 1m | Drama", left, info.Metadata.Top, 160);
        yield return Text("A synopsis that wraps onto two lines", left, info.Synopsis.Top, info.SynopsisWidth);
        yield return Text("Home", left, t.SafeTop + 6, 40);

        if (detail)
        {
            yield return new(LayoutPart.ActionRow, "Actions", new(left, info.Buttons.Top, 300, t.ButtonHeight));
            var x = left;
            foreach (var (name, width) in new[] { ("Play", 100.0), ("Restart", 90.0), ("Watchlist", 100.0), ("More", 40.0) })
            {
                var button = new LayoutBox(x, info.Buttons.Top, width, t.ButtonHeight);
                yield return new(LayoutPart.Button, name, button);
                yield return new(LayoutPart.ButtonIcon, name,
                    new(x + 8, button.CentreY - t.ButtonIconSize / 2, t.ButtonIconSize, t.ButtonIconSize));
                if (name != "More")
                {
                    var baseline = button.CentreY + t.LabelOpticalCentreAboveBaseline;
                    yield return new(LayoutPart.ButtonLabel, name, new(x + 24, baseline - 11.5, width - 32, 14.5), baseline);
                    yield return Text(name, x + 24, baseline - 11.5, width - 32);
                }

                x += width + t.ButtonGap;
            }

            // Play is focused at rest.
            var reach = t.FocusReach;
            yield return new(LayoutPart.FocusRing, "Play",
                new(left - reach, info.Buttons.Top - reach, 100 + 2 * reach, t.ButtonHeight + 2 * reach));
        }

        var slots = shape switch
        {
            LayoutCardShape.Poster => t.Poster,
            LayoutCardShape.Wide => t.Wide,
            _ => t.Cast,
        };
        yield return series
            ? new(LayoutPart.FirstRow, "Season 1", new(left, t.FirstRowLine, 80, t.TabHeight))
            : new(LayoutPart.FirstRow, "HeaderTitle", new(left, t.FirstRowLine, t.ContentWidth, t.Heading.LineHeight));
        var artTop = t.FirstRowLine + (series ? t.TabHeight : t.Heading.LineHeight) + t.GapMedium;
        foreach (var (slotLeft, index) in slots.LeftPositions.Select((left, index) => (left, index)))
        {
            var card = $"card {index + 1}";
            yield return new(LayoutPart.Card, card, new(slotLeft, artTop - t.FocusReach, slots.Width, slots.Height + 40));
            yield return new(LayoutPart.CardArt, card,
                new(slotLeft + slots.ArtworkLeftOffset, artTop, slots.ArtworkWidth, slots.Height));
            yield return Text("Caption", slotLeft, artTop + slots.Height + t.GapSmall, slots.Width);
        }

        var following = page switch
        {
            LayoutCheckPage.DetailMovie => "Similar",
            LayoutCheckPage.DetailSeries => "Cast & Crew",
            _ => "Row 2",
        };
        yield return new(LayoutPart.FollowingSection, following, new(0, t.Platform.Height, t.Platform.Width, 200));
    }
}
