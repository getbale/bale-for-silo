using System.Globalization;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The series Detail page's pinned first screen against Xbox's bottom title-safe line (docs/design-review.md item 4).
/// Arithmetic over the XAML's fixed sizes, not a UWP render check: the console screenshot confirms it.
/// </summary>
public class DetailSeriesLayoutTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XDocument Page = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "DetailPage.xaml"));
    private static readonly XDocument Title = XboxXaml("Controls", "TitleBlock.xaml");
    private static readonly XDocument Strip = XboxXaml("Controls", "VideoDetailsStrip.xaml");
    private static readonly XDocument Theme = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "Skyline.xaml"));

    /// <summary>513 epx: Microsoft's 5% title-safe inset above the bottom of Bale's 540 epx layout.</summary>
    private const double SafeLine = 540 - DetailFocusScroll.TitleSafeInset;

    /// <summary>InterVariable.ttf's line spacing ((1984 + 494) / 2048 em): the line an unsized TextBlock holds, even empty.</summary>
    private const double InterLine = 2478d / 2048;

    [Fact]
    public void CastHasBothDetailSideInsetsWhileEpisodesBleedAtTheEnd()
    {
        Assert.Equal((48d, 6d, 48d, 6d), Thickness(StyleSetter("SkylineDetailCastRailStyle", "services:RailLayout.ContentInset")));
        Assert.Equal((48d, 6d, 0d, 6d), Thickness(StyleSetter("SkylineDetailEpisodeRailStyle", "services:RailLayout.ContentInset")));
    }

    [Fact]
    public void ThePrimaryViewportStaysPinnedWhileSupportingSectionsCentre()
    {
        // TVSeriesDetailView enterPrimary and TvItemDetailScreen.kt's fixed first viewport: the hero, season tabs and
        // episodes never move the page; supporting sections centre within the safe lines.
        var code = Source("DetailPage.xaml.cs");
        Assert.Contains("_seasonsRail.Entered += () => ScrollTo(0);", code);
        Assert.Contains("_episodesRail = AttachDetailRail(EpisodeShelf, FocusMap.Episodes", code);
        Assert.Contains("PlayEpisodeAsync(episode); }, () => ScrollTo(0));", code);
        Assert.Contains("if (enter is null) AnchorSection(section);", Source("DetailPage.Memory.cs"));
        Assert.Contains("ScrollTo(DetailFocusScroll.Target(", code);
        Assert.Contains("DetailFocusScroll.Target(top, RecommendationsSection.ActualHeight", Source("RequestDetailPage.xaml.cs"));
    }

    [Theory]
    [InlineData(false, 290, 315, 7, new double[] { 482, 497.5, 509 })]
    [InlineData(true, 284.5, 310, 2, new double[] { 477, 502.5, 514 })]
    public void CompactHeadingLinesHangEveryFirstRowFromOneLinePerPage(bool textFloor, double landingTop, double detailTop,
        double gap, double[] bottoms)
    {
        var preview = CompactPreview(textFloor);
        var screen = preview.Screen;
        Assert.Equal(landingTop, screen.LandingHeadingTop);
        Assert.Equal(detailTop, screen.DetailHeadingTop);
        Assert.Equal(509, screen.FirstRowBottom);
        Assert.Equal(screen.FirstRowBottom, preview.LandingPlacements.Values.Max(row => row.Bottom));

        // Every kind that can come first hangs from the one Detail line: cast, else trailers on a movie or other leaf page,
        // and on a series or an episode routed to it the episodes, headed by the season band instead of a text heading.
        // Art tops align; only bottoms differ.
        var firstRows = new[]
        {
            (preview.Cast, RailFocusVisual.Card, preview.CastPlacement, false),
            (preview.Trailers, RailFocusVisual.Trailer, preview.TrailersPlacement, false),
            (preview.Episodes, RailFocusVisual.Episode, preview.EpisodePlacement, true),
        };
        Assert.Equal(preview.FirstRowKinds, firstRows.Select(row => row.Item1));
        Assert.Equal(screen.SeasonBandHeight, preview.Episodes.Heading);
        foreach (var (row, visual, placement, series) in firstRows)
        {
            Assert.Equal(screen.PlaceFirstRow(row, series), placement);
            Assert.Equal(detailTop, placement.Top);
            Assert.Equal(gap, placement.Gap);
            Assert.Equal(screen.ActionsBottom + placement.Gap, placement.Top);
            Assert.Equal(detailTop + row.Heading + screen.HeaderGap + screen.RailInset, placement.ArtTop);
            Assert.Equal(series ? detailTop : null, placement.SeasonBandTop);
            AssertRowPlacement(screen, row, visual, placement);
        }
        Assert.Equal(bottoms, firstRows.Select(row => row.Item3.Bottom));

        // The line fits the tallest kind (the series' band and episodes) by default. With the text floor that would put it
        // 3 epx into the actions, so it stays a unit under them and the series row runs 5 epx past the bottom line.
        Assert.Equal(screen.FirstRowBottom - (textFloor ? 204 : 194), screen.HeadingLine(preview.FirstRowKinds, screen.HeaderGap, screen.RailInset));
        Assert.Equal(textFloor ? screen.ActionsBottom + screen.Unit : screen.HeadingLine(preview.FirstRowKinds, screen.HeaderGap,
            screen.RailInset), screen.DetailHeadingTop);

        // Posters never hang from the line; without cast or trailers the poster row rises toward the bottom line, but no
        // closer than a unit to the actions: with the 79 epx title slot it still runs past it.
        var posters = preview.PosterFallbackPlacement;
        Assert.Equal(screen.PlaceFallbackFirstRow(preview.Posters), posters);
        Assert.Equal(screen.ActionsBottom + screen.Unit, posters.Top);
        Assert.Equal(textFloor ? 523.5 : 518, posters.Bottom);
        AssertRowPlacement(screen, preview.Posters, RailFocusVisual.Card, posters);
        // A row that fits on the line hangs from it like the others.
        Assert.Equal(preview.CastPlacement, screen.PlaceFallbackFirstRow(preview.Cast));

        // What runs past the bottom line, per page type (owner, 2026-12-02: report it, keep the sizes).
        Assert.Equal(new Dictionary<string, double>
        {
            ["movie"] = 0,
            ["series"] = textFloor ? 5 : 0,
            ["poster-first movie"] = textFloor ? 14.5 : 9,
        }, preview.Shortfalls);
    }

    private static void AssertRowPlacement(DetailFirstScreenLayout screen, DetailFirstRow row, RailFocusVisual visual,
        DetailRowPlacement placement)
    {
        Assert.True(placement.Gap >= screen.Unit);
        Assert.Equal(Math.Max(0, placement.Bottom - screen.FirstRowBottom), screen.Shortfall(placement));
        Assert.Equal(placement.Bottom, placement.CaptionBottom + row.FocusReserve + screen.RailInset);
        // The focus lift and glow stay inside the row: they may reach the empty foot of the heading's line box (a poster's
        // 11 epx envelope against the 10 epx header gap and rail inset), never the gap above the row.
        var artRoom = CardRailMetrics.Headroom(row.Art, visual);
        Assert.InRange(placement.ArtTop - artRoom, placement.Top, placement.ArtTop);
        Assert.InRange(placement.ArtTop + row.Art + artRoom, placement.ArtTop, placement.CaptionBottom);
        var captionDrop = CardRailMetrics.CaptionFocusDrop(row.Art,
            visual == RailFocusVisual.Trailer ? CardRailMetrics.TrailerScale : CardRailMetrics.ArtScale, row.CaptionGap);
        Assert.True(placement.CaptionBottom + captionDrop + screen.RailInset <= placement.Bottom);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void CompactSeriesAndEpisodeDetailKeepEightEpxGapsWithFourThumbnailSlots(bool textFloor)
    {
        // Owner, 2026-12-02: 8 epx section gaps, the three-line synopsis and the full 79 epx title slot on every page type,
        // the title one section gap under the bar, and one thumbnail size everywhere: Detail's episodes and trailers use
        // the landing shelves' four slots, and posters keep the eight-slot size.
        var preview = CompactPreview(textFloor);
        var screen = preview.Screen;
        var thumbs = RailSlotLayout.HomeLandscape;
        Assert.Equal(4, thumbs.VisibleSlots);
        Assert.Equal((196d, 109d), (thumbs.CardWidth, thumbs.CardHeight));
        Assert.Equal(thumbs.CardHeight, preview.Episodes.Art);
        Assert.Equal(thumbs.CardHeight, preview.Trailers.Art);
        Assert.Equal(RailSlotLayout.HomePoster.CardHeight, preview.Posters.Art);
        Assert.Equal(RailSlotLayout.HomePoster.CardWidth, preview.Cast.Art);
        Assert.Equal(8, screen.SectionGap);
        Assert.Equal(4 * screen.Unit, screen.SectionGap);
        Assert.Equal(3, DetailFirstScreenLayout.SynopsisLines);
        Assert.Equal(79, screen.TitleHeight);
        Assert.Equal(2 * screen.Type.TitleLine, screen.TitleHeight);
        Assert.Equal(Metric("SkylineBarTop") + Metric("SkylineBarHeight") + screen.SectionGap, screen.HeroTop);

        // Series Detail and an episode routed to it: the season band on the Detail line, then four episode cards. They fit
        // with tvOS text sizes and run 5 epx past the bottom line with the text floor. A standalone episode is a leaf page
        // and opens on cast or trailers like a movie, which fits with both.
        var series = screen.PlaceFirstRow(preview.Episodes, series: true);
        Assert.Equal(textFloor ? 5 : 0, screen.Shortfall(series));
        Assert.Equal(0, screen.Shortfall(screen.PlaceFirstRow(preview.Cast, series: false)));
        Assert.Equal(0, screen.Shortfall(screen.PlaceFirstRow(preview.Trailers, series: false)));
    }

    [Fact]
    public void CompactDetailOpensOnCastThenTrailersAndPostersComeAfter()
    {
        // Owner, 2026-12-02: a leaf page's first row is cast if present, else trailers; Collections and More Like This (posters)
        // follow them, and the Details facts come last. A series page opens on its episodes (CompactHeadingLines...).
        var sections = Named("SupportingSections").Elements().Select(element => (string?)element.Attribute(Xaml + "Name")).ToList();
        Assert.Equal(["CastSection", "TrailersSection", "CollectionsSection", "SimilarSection", "DetailsSection"], sections);
        // Collections joins only once it has a row: on a movie just before More Like This, after the trailers.
        Assert.Contains("var target = afterCast ? children.IndexOf(CastSection) + 1 : children.IndexOf(SimilarSection);",
            Source("DetailPage.Collections.cs"));
        Assert.Contains("var afterCast = _detail?.IsSeries == true;", Source("DetailPage.Collections.cs"));
        var gaps = Source("DetailPage.LayoutV2.cs");
        Assert.Contains("var episodesFirst = _detail?.PlaysEpisodes == true;", gaps);
        Assert.Contains("rail.MinHeight = visible && first && !episodesFirst ? tokens.PinnedRowMinimumHeight : 0;", gaps);
    }

    [Fact]
    public void CompactPreviewReportsDetailShortfallsAndRejectsLandingOverflow()
    {
        var compact = CompactPreview();
        var screen = compact.Screen;
        // A Detail row that cannot end on the bottom line runs past it and says by how much.
        var taller = screen.PlaceFirstRow(compact.Episodes with { Art = compact.Episodes.Art + 1 }, series: true);
        Assert.Equal(1, screen.Shortfall(taller));
        // The Detail line never comes closer than a unit to the actions, and a row placed closer is refused.
        Assert.Equal(screen.ActionsBottom + screen.Unit,
            screen.DetailLine([compact.Episodes with { Art = compact.Episodes.Art + 100 }]));
        Assert.Throws<ArgumentOutOfRangeException>(() => (screen with { DetailHeadingTop = screen.ActionsBottom + screen.Unit - 0.5 })
            .PlaceFirstRow(compact.Cast, series: false));
        // Actions 21 epx taller take the line's 5 epx of spare clearance and 16 more: each page type reports what runs past.
        var taller21 = new DetailPreviewLayout(key => key == "SkylineDetailActionHeight" ? Metric(key) + 21 : Metric(key));
        Assert.Equal(new Dictionary<string, double> { ["movie"] = 4.5, ["series"] = 16, ["poster-first movie"] = 30 },
            taller21.Shortfalls);

        // Landing rows must fit: the preview is not published otherwise.
        var poster = compact.LandingRow(LandingRow("poster", subtitle: true));
        Assert.Throws<ArgumentOutOfRangeException>(() => screen.PlaceLandingRow(poster with { Art = poster.Art + 1 },
            compact.LandingHeaderGap, compact.LandingRailInset));
        Assert.Throws<ArgumentOutOfRangeException>(() => new DetailPreviewLayout(key =>
            key == "SkylineRowHeaderGap" ? Metric(key) + 100 : Metric(key)));
    }

    public static TheoryData<string, bool, bool> CompactLandingRows()
    {
        var cases = new TheoryData<string, bool, bool>();
        foreach (var kind in new[] { "poster", "landscape", "square" })
        foreach (var subtitle in new[] { true, false })
        foreach (var textFloor in new[] { true, false })
            cases.Add(kind, subtitle, textFloor);
        return cases;
    }

    [Theory]
    [MemberData(nameof(CompactLandingRows))]
    public void CompactLandingRowsAlignHeadingsAndKeepBothCaptionsInTheSafeArea(string kind, bool subtitle, bool textFloor)
    {
        var preview = CompactPreview(textFloor);
        var screen = preview.Screen;
        var media = LandingRow(kind, subtitle);
        var row = preview.LandingRow(media);
        var placement = preview.LandingPlacement(media);

        Assert.Equal(screen.LandingHeadingTop, placement.Top);
        Assert.Equal(placement.Top + row.Heading + preview.LandingHeaderGap + preview.LandingRailInset, placement.ArtTop);
        Assert.Equal(screen.LandingInfoBottom + placement.Gap, placement.Top);
        Assert.Equal(placement.Top - screen.LandingRowsTop, preview.LandingLeadGap(media));
        Assert.Equal(placement.Bottom, placement.CaptionBottom + row.FocusReserve + preview.LandingRailInset);
        Assert.True(placement.Gap >= screen.Unit);
        Assert.True(placement.Bottom <= screen.FirstRowBottom);
        // The poster row fills the landing line to the bottom line; the others end shorter by their art and caption gap.
        // The thumbnails follow RailSlotLayout.LandingLandscapeSlots.
        var posterGap = Metric("SkylineCaptionGapHome");
        var (art, captionGap) = kind switch
        {
            "poster" => (RailSlotLayout.HomePoster.CardHeight, posterGap),
            "landscape" => (RailSlotLayout.HomeLandscape.CardHeight, Metric("SkylineCaptionGapThumb")),
            _ => (RailSlotLayout.HomePoster.CardWidth, posterGap),
        };
        var bottomWithSubtitle = screen.FirstRowBottom - (RailSlotLayout.HomePoster.CardHeight - art) - (posterGap - captionGap);
        Assert.Equal(subtitle ? bottomWithSubtitle : bottomWithSubtitle - (textFloor ? 15.5 : 13), placement.Bottom);
        var artRoom = CardRailMetrics.Headroom(row.Art, RailFocusVisual.Card);
        Assert.InRange(placement.ArtTop - artRoom, placement.Top + row.Heading, placement.ArtTop);
        Assert.InRange(placement.ArtTop + row.Art + artRoom, placement.ArtTop, placement.CaptionBottom);
        Assert.True(placement.CaptionBottom + CardRailMetrics.CaptionFocusDrop(row.Art, CardRailMetrics.ArtScale, row.CaptionGap)
            + preview.LandingRailInset <= placement.Bottom);

        if (!textFloor)
            Assert.Equal(placement.Bottom - row.FocusReserve, placement.Top + HomeRowVirtualization.EstimateInnerRowHeight(media));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void CompactLandingRowGapKeepsNeighboursOffTheFirstScreen(bool textFloor)
    {
        var preview = CompactPreview(textFloor);
        var screen = preview.Screen;
        var gap = preview.LandingRowGap;
        Assert.Equal(6, preview.LandingPlacements.Count);

        foreach (var (row, placement) in preview.LandingPlacements)
        {
            Assert.True(placement.Bottom - row.FocusReserve + gap >= 540);
            Assert.True(placement.Top - gap <= screen.LandingRowsTop);
        }

        // And it is the smallest such gap: the shortest row's next heading starts right at the canvas bottom.
        Assert.Contains(preview.LandingPlacements, pair => pair.Value.Bottom - pair.Key.FocusReserve + gap == screen.CanvasHeight
            || pair.Value.Top - gap == screen.LandingRowsTop);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void CompactDetailSecondSectionStartsOffScreenForEveryFirstRow(bool textFloor)
    {
        var preview = CompactPreview(textFloor);
        var sectionGap = Metric("SkylineDetailSectionGap");
        foreach (var (row, placement, mayLackSecondary) in new[]
        {
            (preview.Cast, preview.CastPlacement, false),
            (preview.Trailers, preview.TrailersPlacement, true),
            (preview.Episodes, preview.EpisodePlacement, false),
            (preview.Posters, preview.PosterFallbackPlacement, true),
        })
        {
            var restingBottom = placement.Bottom - row.FocusReserve;
            if (mayLackSecondary) restingBottom -= row.LineGap + row.Secondary;

            var gap = preview.DetailSecondSectionGap(row, placement, sectionGap);
            Assert.True(restingBottom + gap >= 540);
            Assert.Equal(Math.Max(sectionGap, 540 - restingBottom), gap);
        }
    }

    private static MediaRow LandingRow(string kind, bool subtitle)
    {
        var (shape, type) = kind switch
        {
            "landscape" => (CardShape.Landscape, "episode"),
            "square" => (CardShape.Poster, "audiobook"),
            _ => (CardShape.Poster, "movie"),
        };
        var card = new MediaCard($"{kind}-1", type, kind, subtitle ? "2024" : null, null, null, null, null, null, null, null, null,
            null, [], null, null, null);
        return new MediaRow(kind, kind, "recently_added", false, shape, [card]);
    }

    [Theory]
    [InlineData(0, 172.5)]
    [InlineData(1, 189.5)]
    [InlineData(2, 204.5)]
    [InlineData(3, 219.5)]
    public void CompactHeroStaysAtTheLandingTopWithSectionGaps(int synopsisLines, double creditTop)
    {
        // The same info box on landing pages and every Detail page type, so opening Detail moves nothing.
        var screen = CompactPreview().Screen;
        Assert.Equal(68, screen.HeroTop);
        Assert.Equal(8, screen.SectionGap);
        Assert.Equal(79, screen.TitleHeight);
        var metadataTop = screen.HeroTop + screen.TitleHeight + screen.SectionGap;
        Assert.Equal(155, metadataTop);
        // The credit follows the actual synopsis by one unit, or the metadata when there is none.
        var synopsis = synopsisLines == 0 ? 0 : screen.Unit + synopsisLines * screen.Type.SynopsisLine;
        Assert.Equal(creditTop, metadataTop + screen.Type.Metadata + synopsis + screen.Unit);
        Assert.True(creditTop + screen.Type.Credit <= screen.StripTop - screen.SectionGap);
        Assert.Equal(screen.HeroTop + screen.TitleBlockHeight, 219.5 + screen.Type.Credit);
        Assert.Equal(240, screen.StripTop);
        Assert.Equal(262, screen.LandingInfoBottom);
        Assert.Equal(270, screen.ActionsTop);
        Assert.Equal(308, screen.ActionsBottom);
        Assert.Equal(screen.LandingInfoBottom + screen.SectionGap, screen.ActionsTop);
        Assert.Equal(screen.LandingInfoBottom + screen.Unit, screen.LandingRowsTop);
        Assert.Equal(Height(Named("Actions")), screen.Type.Actions);
        Assert.Equal(Height(Named("PlaybackSummary")), screen.Type.VideoDetails);
        Assert.Equal(Height(Named("Seasons").Descendants(Ui + "ToggleButton").Single()), screen.Type.SeasonTab);
    }

    internal static DetailPreviewLayout CompactPreview(bool textFloor = false) => new(key => textFloor ? key switch
    {
        "SkylineCaptionTitleLineHeight" or "SkylineDetailEpisodeTitleLineHeight" => 18,
        "SkylineCaptionSubtitleLineHeight" => 15.5,
        "SkylineDetailEpisodeMetadataLineHeight" or "SkylineDetailTrailerTitleSize" => 15,
        "SkylineDetailTrailerSecondarySize" => 12,
        _ => Metric(key),
    } : Metric(key));

    /// <summary>Content-space bottoms of the episode card's caption and of the rail's resting padding below it.</summary>
    private static (double Caption, double Rail) EpisodeBottoms(double heroTop)
    {
        var editorial = Named("CreditLine").Parent!;
        var y = heroTop + editorial.Elements().Sum(RowHeight)
            + RowHeight(Named("PlaybackSummary")) + Thickness(Attribute(Named("PlaybackBlock"), "Margin")).Top
            + Height(Named("Actions")) + Thickness(Attribute(Named("ActionsRow"), "Margin")).Top
            + RowHeight(Named("ActionStatus"));

        y += Thickness(Attribute(Named("EpisodesSection"), "Margin")).Top;
        // Season tabs: one chip inside the items panel's margin (TvSeasonPicker.kt).
        var seasons = Named("Seasons");
        var tabs = Thickness(Attribute(seasons.Descendants(Ui + "StackPanel").Single(), "Margin"));
        y += tabs.Top + Height(seasons.Descendants(Ui + "ToggleButton").Single()) + tabs.Bottom;

        // The episode rail: RailLayout's resting padding, the still and both caption lines (TvDetailEpisodeRail.kt).
        var inset = Thickness(StyleSetter("SkylineDetailEpisodeRailStyle", "services:RailLayout.ContentInset"));
        var (padding, _) = CardRailMetrics.Layout(Metric("SkylineDetailEpisodeWidth"), Metric("SkylineDetailEpisodeHeight"),
            new RailInsets(inset.Left, inset.Top, inset.Right, inset.Bottom), RailFocusVisual.Episode);
        var caption = y + padding.Top + Metric("SkylineDetailEpisodeHeight") + Metric("SkylineDetailEpisodeCaptionGap")
            + Metric("SkylineDetailEpisodeTitleLineHeight") + Metric("SkylineDetailEpisodeCaptionLineGap")
            + Metric("SkylineDetailEpisodeMetadataLineHeight");
        return (caption, caption + padding.Bottom);
    }

    private static double RowHeight(XElement row)
    {
        var margin = row.Attribute("Margin") is { } value ? Thickness((string)value) : default;
        return margin.Top + margin.Bottom + Height(row);
    }

    private static double Height(XElement element)
    {
        if (element.Attribute("Height") is { } height) return Resolve((string)height);
        if (element.Attribute("Style") is { } style && StyleSetterOrNull(Key((string)style), "Height") is { } styled)
            return Resolve(styled);
        // The hero's action row: its tallest button.
        if (element.Name == Ui + "ItemsControl") return element.Elements(Ui + "Button").Max(Height);
        // ActionStatus: one line of Inter at its size, held while the status is empty too.
        if (element.Name == Ui + "TextBlock") return Number(element, "FontSize") * InterLine;
        throw new InvalidOperationException($"No height for {element.Name.LocalName}");
    }

    private static XDocument XboxXaml(params string[] path) =>
        XDocument.Load(Path.Combine([AppContext.BaseDirectory, "xbox-xaml", .. path]));

    private static XElement Named(string name) =>
        Page.Descendants().Concat(Title.Descendants()).Concat(Strip.Descendants())
            .Single(element => (string?)element.Attribute(Xaml + "Name") == name);

    private static string StateSetter(string state, string target) => Attribute(Page.Descendants(Ui + "VisualState")
        .Single(element => (string?)element.Attribute(Xaml + "Name") == state)
        .Descendants(Ui + "Setter").Single(setter => (string?)setter.Attribute("Target") == target), "Value");

    private static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));

    private static XElement Resource(string key) =>
        Theme.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);

    private static string StyleSetter(string key, string property) => StyleSetterOrNull(key, property)
        ?? throw new InvalidOperationException($"{key} sets no {property}");

    private static string? StyleSetterOrNull(string key, string property)
    {
        var style = Resource(key);
        var setter = style.Elements(Ui + "Setter").SingleOrDefault(element => (string?)element.Attribute("Property") == property);
        if (setter is not null) return Attribute(setter, "Value");
        return style.Attribute("BasedOn") is { } basedOn ? StyleSetterOrNull(Key((string)basedOn), property) : null;
    }

    private static string Key(string reference) => Regex.Match(reference, @"^\{StaticResource (\w+)\}$").Groups[1].Value;

    private static double Resolve(string value) =>
        value.StartsWith('{') ? Metric(Key(value)) : double.Parse(value, CultureInfo.InvariantCulture);

    private static double Metric(string key) => double.Parse(Resource(key).Value, CultureInfo.InvariantCulture);

    private static double Number(XElement element, string name) =>
        element.Attribute(name) is { } value ? Resolve((string)value) : 0;

    private static string Attribute(XElement element, string name) => (string?)element.Attribute(name)
        ?? throw new InvalidOperationException($"{element.Name.LocalName} has no {name}");

    private static (double Left, double Top, double Right, double Bottom) Thickness(string value)
    {
        if (value.StartsWith('{')) value = Resource(Key(value)).Value;
        var parts = value.Split(',').Select(part => double.Parse(part, CultureInfo.InvariantCulture)).ToArray();
        return (parts[0], parts[1], parts[2], parts[3]);
    }

    private static (double Left, double Top, double Right, double Bottom) Thickness(XElement resource) =>
        Thickness(resource.Value);
}
