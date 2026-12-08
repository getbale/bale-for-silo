using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Views;

namespace Bale.Xbox.Services;

/// <summary>The column frame and card family for a MediaGrid (docs/ui-structure-audit.md, Stage 4).</summary>
internal sealed record MediaGridSpec(MediaCardKind Kind, RailSlotLayout Frame)
{
    // TVCatalogGrid.swift:24,41-42,115: Library Browse, Library Collections and Person use centred captions.
    public static MediaGridSpec Posters { get; } = new(MediaCardKind.GridPoster, MediaGridLayout.Frame(6));

    // CatalogGrid.swift:35-44,255-277: the pushed catalogs render portrait Home cards with left captions.
    public static MediaGridSpec Catalog { get; } = new(MediaCardKind.GridHomePoster, MediaGridLayout.Frame(8));

    // WatchlistView.swift:38-43,201,249-252; FavoritesView.swift:331-336: dense Home posters.
    public static MediaGridSpec SavedList { get; } = new(MediaCardKind.GridHomePoster, MediaGridLayout.Frame(8));

    internal static MediaGridSpec Calendar { get; } = new(MediaCardKind.CalendarWide, RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Wide));

    // SearchView.swift:281-291: centred-caption posters. Bale aligns six to the Calendar frame.
    public static MediaGridSpec Search { get; } = new(MediaCardKind.GridPoster, MediaGridLayout.Frame(6));
}

internal static class MediaGridLayout
{
    /// <summary>TVCatalogGrid.swift:41 (40 pt): every container's trailing margin (SkylineMediaGridItemMargin).</summary>
    public const double ColumnGap = 20;
    private const double MinBreathing = 10;

    /// <summary>TVCatalogGrid.swift:42 (60 pt): from a caption's bottom to the next row's art, focus headroom included.</summary>
    public const double RowGap = 30;

    public static RailSlotLayout Frame(int columns) => RailSlotLayout.Measure(columns, ColumnGap, MinBreathing);

    /// <summary>
    /// Fits the preset into the grid's padded viewport. Keep all columns when a narrower viewport (such as Library
    /// Browse's expanded alphabet rail) needs smaller cards, and leave whole 960 epx presets at their resting size.
    /// </summary>
    public static RailSlotLayout Measure(double available, MediaGridSpec spec)
    {
        var frame = spec.Frame;
        var slotWidth = available / frame.VisibleSlots;
        if (slotWidth >= frame.Pitch) return frame;

        // During resizing, allow for panels that round each container to whole epx. The last column must still fit.
        var contentWidth = Math.Max(frame.Gap + 1, Math.Floor(slotWidth)) * frame.VisibleSlots;
        var canvas = contentWidth + frame.SideInset + frame.TrailingInset;
        return RailSlotLayout.Measure(frame.VisibleSlots, frame.Gap, frame.MinBreathing, canvasWidth: canvas);
    }

    /// <summary>Card art height: 2:3 posters, square audiobook covers (MediaCard.PosterAspectRatio).</summary>
    public static double CardHeight(double cardWidth, double posterAspectRatio) =>
        RailSlotLayout.RoundToHalf(cardWidth / posterAspectRatio);

    /// <summary>
    /// The focus envelope above a grid card's art (its ring, glow and 1.05 lift; TVCardFocusStyle.swift:5,71), kept
    /// inside each item so bring-into-view includes it. Header gaps subtract the 13 epx headroom on the Xbox canvas.
    /// </summary>
    public static double Headroom(double cardHeight) => Math.Max(CardRailMetrics.GridTopInset, CardRailMetrics.Headroom(cardHeight));
}
