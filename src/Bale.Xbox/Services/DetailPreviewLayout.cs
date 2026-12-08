using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Xbox.Services;

/// <summary>Measures the compact preview using Skyline's type tokens and the shared rail geometry.</summary>
internal sealed class DetailPreviewLayout
{
    // All vertical gaps, except the solved gap before the first row, use this unit.
    private const double Unit = 2;
    internal const double MetadataFontSize = 12;
    internal const double RatingFontSize = 9;
    internal const double RatingPaddingAndBorder = 4.5;

    private readonly double _landingHeading;
    private readonly double _landingCaptionGap;
    private readonly double _landingThumbCaptionGap;
    private readonly double _landingCaptionTitle;
    private readonly double _landingCaptionLineGap;
    private readonly double _landingCaptionSubtitle;
    private readonly Dictionary<DetailFirstRow, DetailRowPlacement> _landingPlacements = new();

    internal DetailPreviewLayout(Func<string, double> metric)
    {
        var type = new DetailTypeRamp(
            RailSlotLayout.RoundToHalf(metric("SkylineDetailTitleLineHeight")),
            Math.Max(DetailFirstScreenLayout.FitLine(MetadataFontSize), DetailFirstScreenLayout.FitLine(RatingFontSize, RatingPaddingAndBorder)),
            RailSlotLayout.RoundToHalf(metric("SkylineDetailSynopsisLineHeight")),
            DetailFirstScreenLayout.FitLine(metric("SkylineDetailCreditSize")),
            metric("SkylineDetailPlaybackSummaryHeight"),
            metric("SkylineDetailActionHeight"),
            metric("SkylineChipHeight"));
        Screen = new DetailFirstScreenLayout(DetailFocusScroll.TitleSafeInset, 540 - DetailFocusScroll.TitleSafeInset,
            2 * Unit, Unit, metric("SkylineBarTop") + metric("SkylineBarHeight"), type,
            LandingHeadingTop: 0, DetailHeadingTop: 0);

        var heading = metric("SkylineSectionHeaderLineHeight");
        // One thumbnail size everywhere (owner, 2026-12-02): Detail's episodes and trailers use the landing shelves' four slots.
        var landscape = RailSlotLayout.HomeLandscape.CardHeight;
        var poster = RailSlotLayout.HomePoster;
        var castLine = metric("SkylineDetailCastLineHeight");
        Cast = WithFocus(new(heading, poster.CardWidth, 4 * Unit, castLine, Unit, castLine, 0), RailFocusVisual.Card);
        Trailers = WithFocus(new(heading, landscape, 3 * Unit, DetailFirstScreenLayout.FitLine(metric("SkylineDetailTrailerTitleSize")),
            3 * Unit, DetailFirstScreenLayout.FitLine(metric("SkylineDetailTrailerSecondarySize")), 0), RailFocusVisual.Trailer);
        Posters = WithFocus(new(heading, poster.CardHeight, 4 * Unit, metric("SkylineCaptionTitleLineHeight"), Unit,
            metric("SkylineCaptionSubtitleLineHeight"), 0), RailFocusVisual.Card);
        // A series heads its episode row with the season band, not a text heading (owner, 2026-12-02).
        Episodes = WithFocus(new(Screen.SeasonBandHeight, landscape, 4 * Unit, metric("SkylineDetailEpisodeTitleLineHeight"),
            2 * Unit, metric("SkylineDetailEpisodeMetadataLineHeight"), 0), RailFocusVisual.Episode);

        // Landing rows (BrowsePage's RowTemplate) keep Browse's header gap, slot rail inset and Home card captions.
        _landingHeading = heading;
        _landingCaptionGap = metric("SkylineCaptionGapHome");
        _landingThumbCaptionGap = metric("SkylineCaptionGapThumb");
        _landingCaptionTitle = metric("SkylineCaptionTitleLineHeight");
        _landingCaptionLineGap = metric("SkylineCaptionLineGap");
        _landingCaptionSubtitle = metric("SkylineCaptionSubtitleLineHeight");
        LandingHeaderGap = metric("SkylineRowHeaderGap");

        // Each page family's heading line fits its tallest focused row kind that can come first. A landing row's art is a
        // poster, a square cover (audiobooks) or a thumbnail, with or without the second caption line
        // (CardView.SubtitleVisibility); StackPanel.Spacing keeps the line gap either way (AGENTS.md). Detail opens on cast,
        // else trailers, or on a series (and an episode routed to it) on its episode band, which an empty season keeps.
        // Poster rows come after them (owner, 2026-12-02).
        var landingArt = new[] { (poster.CardHeight, false), (poster.CardWidth, false), (landscape, true) };
        var landingKinds = (from kind in landingArt
                            from subtitle in new[] { true, false }
                            select LandingRow(kind.Item1, kind.Item2, subtitle)).ToArray();
        FirstRowKinds = (DetailFirstRow[])[Cast, Trailers, Episodes];
        Screen = Screen with
        {
            LandingHeadingTop = Screen.HeadingLine(landingKinds, LandingHeaderGap, LandingRailInset),
            DetailHeadingTop = Screen.DetailLine(FirstRowKinds),
        };

        // Detail rows that cannot end on the bottom line run past it and report by how much (owner, 2026-12-02: keep the
        // sizes). Landing rows must fit: a type ramp that cannot fit them leaves the default layout.
        CastPlacement = Screen.PlaceFirstRow(Cast, series: false);
        TrailersPlacement = Screen.PlaceFirstRow(Trailers, series: false);
        EpisodePlacement = Screen.PlaceFirstRow(Episodes, series: true);
        PosterFallbackPlacement = Screen.PlaceFallbackFirstRow(Posters);
        Shortfalls = new Dictionary<string, double>
        {
            ["movie"] = Math.Max(Screen.Shortfall(CastPlacement), Screen.Shortfall(TrailersPlacement)),
            ["series"] = Screen.Shortfall(EpisodePlacement),
            ["poster-first movie"] = Screen.Shortfall(PosterFallbackPlacement),
        };
        foreach (var row in landingKinds) _landingPlacements[row] = Screen.PlaceLandingRow(row, LandingHeaderGap, LandingRailInset);
        LandingRowGap = Screen.LandingRowGap(_landingPlacements);
    }

    internal DetailFirstScreenLayout Screen { get; }
    internal DetailFirstRow Cast { get; }
    internal DetailFirstRow Trailers { get; }
    internal DetailFirstRow Posters { get; }
    internal DetailFirstRow Episodes { get; }

    /// <summary>The row kinds Detail's first row can be: cast, else trailers, or a series page's episodes.</summary>
    internal IReadOnlyList<DetailFirstRow> FirstRowKinds { get; }

    internal DetailRowPlacement CastPlacement { get; }
    internal DetailRowPlacement TrailersPlacement { get; }

    /// <summary>Series Detail's first row: the episode band under the season tabs.</summary>
    internal DetailRowPlacement EpisodePlacement { get; }

    /// <summary>A leaf page with neither cast nor trailers: its first poster row (Collections or More Like This).</summary>
    internal DetailRowPlacement PosterFallbackPlacement { get; }

    /// <summary>
    /// How far each Detail page type's first row runs past the bottom line: a movie opening on cast or trailers, a series
    /// or routed episode, a movie opening on posters. 0 where it fits.
    /// </summary>
    internal IReadOnlyDictionary<string, double> Shortfalls { get; }

    /// <summary>SkylineRowHeaderGap: MediaRail.HeaderGap on landing rows.</summary>
    internal double LandingHeaderGap { get; }

    /// <summary>SkylineBrowseSlotRailInset's top and bottom.</summary>
    internal double LandingRailInset => HomeRowVirtualization.RailVerticalInset;

    /// <summary>Every landing row kind, heading-aligned on the first screen.</summary>
    internal IReadOnlyDictionary<DetailFirstRow, DetailRowPlacement> LandingPlacements => _landingPlacements;

    /// <summary>SkylineRowGap: the space below each landing row (<see cref="DetailFirstScreenLayout.LandingRowGap"/>).</summary>
    internal double LandingRowGap { get; }

    // The next section must clear the canvas even when a trailer or poster rail has no secondary captions.
    // The series band reserves the full episode row height, including in an empty season.
    internal double DetailSecondSectionGap(DetailFirstRow row, DetailRowPlacement placement, double sectionGap)
    {
        var optionalCaptionHeight = row == Trailers || row == Posters ? row.LineGap + row.Secondary : 0;
        return Math.Max(sectionGap, Screen.GapToNextScreen(row, placement with { Bottom = placement.Bottom - optionalCaptionHeight }));
    }

    /// <summary>A landing row's kind: its tallest art (HomeRowVirtualization.CardHeight, on the half-epx grid) and caption lines.</summary>
    internal DetailFirstRow LandingRow(MediaRow row) =>
        LandingRow(RailSlotLayout.RoundToHalf(HomeRowVirtualization.CardHeight(row)),
            row.Shape == CardShape.Landscape, row.Cards.Any(card => !string.IsNullOrEmpty(card.Subtitle)));

    internal DetailRowPlacement LandingPlacement(MediaRow row) => _landingPlacements[LandingRow(row)];

    /// <summary>
    /// From the top of the rows' viewport to the row, when the row is heading-aligned: the first row's top padding and
    /// the scroll position every row pins to. 0 for a row kind the constructor did not place.
    /// </summary>
    internal double LandingLeadGap(MediaRow row) =>
        _landingPlacements.TryGetValue(LandingRow(row), out var placement) ? placement.Top - Screen.LandingRowsTop : 0;

    private DetailFirstRow LandingRow(double art, bool thumb, bool subtitle) =>
        WithFocus(new(_landingHeading, art, thumb ? _landingThumbCaptionGap : _landingCaptionGap, _landingCaptionTitle,
            _landingCaptionLineGap, subtitle ? _landingCaptionSubtitle : 0, 0), RailFocusVisual.Card);

    private static DetailFirstRow WithFocus(DetailFirstRow row, RailFocusVisual visual)
    {
        var captions = row.CaptionGap + row.Caption + row.LineGap + row.Secondary;
        var artBeyondCaptions = CardRailMetrics.Headroom(row.Art, visual) - captions;
        var scale = visual == RailFocusVisual.Trailer ? CardRailMetrics.TrailerScale : CardRailMetrics.ArtScale;
        var captionDrop = CardRailMetrics.CaptionFocusDrop(row.Art, scale, row.CaptionGap);
        return row with { FocusReserve = DetailFirstScreenLayout.FocusReserve(Math.Max(artBeyondCaptions, captionDrop)) };
    }
}
