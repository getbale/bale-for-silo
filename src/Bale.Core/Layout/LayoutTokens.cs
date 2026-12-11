using Bale.Core.Native;

namespace Bale.Core.Layout;

/// <summary>Canvas and safe insets in the platform's authoring units.</summary>
public readonly record struct LayoutPlatform(
    double Width, double Height, double SafeSide, double SafeTop, double Step)
{
    public static LayoutPlatform Xbox { get; } = new(960, 540, 48, 27, 0.5);
    public static LayoutPlatform TvOs { get; } = new(1920, 1080, 80, 60, 1);
    public static LayoutPlatform Roku { get; } = new(1920, 1080, 96, 54, 3);
    public static LayoutPlatform AndroidTv { get; } = Xbox;
}

public readonly record struct LayoutText(double Size, double LineHeight);

public readonly record struct LayoutBand(double Top, double Bottom)
{
    public double Height => Bottom - Top;
}

public readonly record struct InfoBoxLayout(
    LayoutBand Logo, LayoutBand Metadata, LayoutBand Synopsis, LayoutBand Details, LayoutBand Buttons, double SynopsisWidth);

public readonly record struct CardSlots(
    double MinimumWidth, double Width, double Height, double Pitch, double ArtworkWidth, double ArtworkLeftOffset,
    IReadOnlyList<double> LeftPositions)
{
    public int Count => LeftPositions.Count;
}

public readonly record struct FirstRowHeights(double Poster, double Wide, double Episodes, double Cast)
{
    public double Tallest => Math.Max(Math.Max(Poster, Wide), Math.Max(Episodes, Cast));
}

public readonly record struct BackdropLayout(
    double Height, double OpaqueThroughX, double MiddleScrimX, double ClearFromX, double ClearThroughY, double RowScrimY);

/// <summary>Foundation tokens and TV layout geometry from docs/ui/ui-spec.md.</summary>
public sealed class LayoutTokens
{
    private readonly NativeLayoutTokensTable _t;

    public const double DialogScrimOpacity = 0.62;
    public const double MenuScrimOpacity = 0.40;
    // ui-layout-overlays.py draws a one-pixel separator inside its S gap.
    public const double MenuDividerLine = 1;
    public const int SynopsisLines = 2;
    public const int CardCaptionLines = 1;
    public const double PosterAspect = 2.0 / 3;
    public const double WideAspect = 16.0 / 9;
    public const double CastAspect = 1;

    public const int SkeletonSweepMilliseconds = 1600;
    public const double SkeletonSweepOpacity = 0.07;
    public const int LoadingMarkMilliseconds = 1500;
    public const int LoadingMarkStaggerMilliseconds = 180;
    public const double LoadingMarkOutlineOpacity = 0.35;
    public const double LoadingMarkInkOutlineOpacity = 0.45;
    public const double LoadingMarkCornerRatio = 0.24;
    public const double LoadingMarkPaddingRatio = 0.20;
    public const double LoadingMarkBandRatio = 1.0 / 9;
    public double LoadingMarkZone => _t.LoadingMarkZone;
    public double LoadingMarkInline => _t.LoadingMarkInline;
    public double LoadingMarkZoneOutline => _t.LoadingMarkZoneOutline;
    public double LoadingMarkInlineOutline => _t.LoadingMarkInlineOutline;

    public const int LoadingBarMilliseconds = 1400;
    public const double PlayerStartSegmentFraction = 0.30;
    public const double PlayerStartTrackOpacity = 0.20;
    public double PlayerStartBarHeight => _t.PlayerStartBarHeight;
    public double PlayerStartBlur => _t.PlayerStartBlur;
    public double PlayerStartLogoHeight => _t.PlayerStartLogoHeight;
    // B.4 Loading, player buffering (owner 12-07): the start bar on the timeline's line over a bottom shade, black
    // 55 % at the screen's bottom edge to clear 30u above the bar.
    public const double PlayerBufferingShadeOpacity = 0.55;
    public double PlayerBufferingShadeRise => 30 * Unit;

    public const double AppStartTrackOpacity = 0.12;
    public const double AppStartSegmentFraction = 0.40;
    public double AppStartBarWidth => _t.AppStartBarWidth;
    public double AppStartBarHeight => _t.AppStartBarHeight;
    public double AppStartWordmarkOffset => _t.AppStartWordmarkOffset;
    public double AppStartBarOffset => _t.AppStartBarOffset;

    // Inter Variable, the bundled UI font (src/Bale.Xbox/Assets/Fonts/InterVariable.ttf), in font units from its head,
    // hhea and OS/2 tables; LayoutTokensTests reads the file and checks them. The variable font's MVAR varies only the
    // x-height, and only along the optical-size axis above its default of 14, so these hold for every weight.
    public const int InterUnitsPerEm = 2048;
    public const int InterCapHeightUnits = 1490; // OS/2 sCapHeight, 0.728 em
    public const int InterXHeightUnits = 1118; // OS/2 sxHeight, 0.546 em
    public const int InterAscentUnits = 1984; // hhea, OS/2 typo and OS/2 win ascender
    public const int InterDescentUnits = 494; // the same tables' descender, as a positive value

    public LayoutTokens(LayoutPlatform platform)
    {
        _t = BaleCoreLayout.ComputeTokens(platform);
        Platform = platform;
        Poster = _t.Poster.ToManaged();
        Wide = _t.Wide.ToManaged();
        Cast = _t.Cast.ToManaged();
        CalendarWide = _t.CalendarWide.ToManaged();
        Rows = _t.Rows.ToManaged();
        InfoBox = _t.InfoBox.ToManaged();
        Backdrop = _t.Backdrop.ToManaged();
    }

    internal NativeLayoutTokensTable Native => _t;

    public LayoutPlatform Platform { get; }
    public double Unit => _t.Unit;
    public static LayoutTokens Xbox { get; } = new(LayoutPlatform.Xbox);

    public double LogoMaxWidth => _t.LogoMaxWidth;
    public double BackdropLeft => _t.BackdropLeft;
    public double BackdropWidth => _t.BackdropWidth;
    public double ProgressHeight => _t.ProgressHeight;
    public double ProgressInset => _t.ProgressInset;
    // Mixed-case labels centre on their optical centre, halfway between the middle of the capitals and the middle of the
    // lowercase (ui-spec §B.1). A label's normal line box has its baseline one ascender below the top, so its centre lies
    // (ascender - descender) / 2 above the baseline; the optical centre lies lower than that centre by the difference, so
    // the box is lifted by it. A bottom margin moves a centred box by half its size, hence twice the lift, snapped down.
    public double LabelOpticalCentreAboveBaseline => _t.LabelOpticalCentreAboveBaseline;
    public double LabelBoxLift => _t.LabelBoxLift;
    public double ButtonLabelMarginBottom => _t.ButtonLabelMarginBottom;
    // The icon box is the body text size, so the glyph sits near the label's cap height (ui-spec §B.1).
    public double ButtonIconSize => _t.ButtonIconSize;
    public double WatchBadgeSize => _t.WatchBadgeSize;
    public double WatchCheckSize => _t.WatchCheckSize;
    public double ButtonGap => _t.ButtonGap;
    public double SeasonRailGap => _t.SeasonRailGap;
    public double HeadingRailTop => _t.HeadingRailTop;
    public double DetailLeadGap => _t.DetailLeadGap;
    public double EpisodeRailHeight => _t.EpisodeRailHeight;
    public double RowHeaderToViewport => _t.RowHeaderToViewport;

    public double GapSmall => _t.GapSmall;
    public double GapMedium => _t.GapMedium;
    public double GapLarge => _t.GapLarge;
    public LayoutText Caption => _t.Caption.ToManaged();
    public LayoutText Body => _t.Body.ToManaged();
    public LayoutText Heading => _t.Heading.ToManaged();
    public LayoutText PageTitle => _t.PageTitle.ToManaged();
    public LayoutText DialogTitle => _t.DialogTitle.ToManaged();
    public double ButtonHeight => _t.ButtonHeight;
    // Menu and picker rows (ui-spec §B.3): one line, 20u, without details; two lines, 24u, with the choice over its details.
    public double MenuRowHeight => _t.MenuRowHeight;
    public double MenuDetailRowHeight => _t.MenuDetailRowHeight;
    public double MenuRowHeightFor(bool hasDetails) => hasDetails ? _t.MenuDetailRowHeight : _t.MenuRowHeight;
    // A focused row is a pill: its radius is half its height.
    public double MenuRowRadius(double rowHeight) => Snap(rowHeight / 2);
    // A capped list's hint is half of the row it cuts.
    public double MenuHint(double cutRowHeight) => Snap(cutRowHeight / 2);
    public double TabHeight => _t.TabHeight;
    public double PillHeight => _t.PillHeight;
    public double TopBarHeight => _t.TopBarHeight;
    public double TopBarIconSize => _t.TopBarIconSize;
    public double TopBarLabelGap => _t.TopBarLabelGap;
    public double TopBarLabelEndPadding => _t.TopBarLabelEndPadding;
    public double TopBarMarkHeight => _t.TopBarMarkHeight;
    public double TopBarCursor => _t.TopBarCursor;
    public double TopBarWordmarkShadowBlur => _t.TopBarWordmarkShadowBlur;
    public const int TopBarFadeMilliseconds = 150;
    public double TopBarBottom => _t.TopBarBottom;
    public LayoutBand InfoBoxTopFade => _t.InfoBoxTopFade.ToManaged();
    public double CalendarHeaderTop => _t.CalendarHeaderTop;
    public double CalendarStripTop => _t.CalendarStripTop;
    public double CalendarGridTop => _t.CalendarGridTop;
    public double CalendarGridPitch => _t.CalendarGridPitch;
    public double CalendarDayWidth => _t.CalendarDayWidth;
    public double CalendarDayHeight => _t.CalendarDayHeight;
    public double CalendarTodayWidth => _t.CalendarTodayWidth;
    public double CalendarTodayHeight => _t.CalendarTodayHeight;
    public double CalendarTodayBottom => _t.CalendarTodayBottom;
    public double CalendarEmptyIconSize => _t.CalendarEmptyIconSize;
    public double CalendarPickerCellWidth => _t.CalendarPickerCellWidth;
    public double CalendarPickerCellGap => _t.CalendarPickerCellGap;
    public double CalendarPickerWidth => _t.CalendarPickerWidth;
    /// <summary>Between the four rows of months or years, with half above and below: as tall as the weekdays and six weeks.</summary>
    public double CalendarPickerLevelGap =>
        (6 * CalendarPickerCellGap + Caption.LineHeight + 2 * TabHeight - GapSmall) / 4;
    public double CalendarTriangleWidth => _t.CalendarTriangleWidth;
    public double CalendarTriangleHeight => _t.CalendarTriangleHeight;
    public double CalendarTriangleOffset => _t.CalendarTriangleOffset;
    public const double CalendarLogoWidth = 0.70;
    public const double CalendarLogoHeight = 0.60;
    public const double CalendarLogoPosterBlur = 16;
    public const double CalendarLogoPosterBrightness = 0.40;
    public const double CalendarLogoShadowOpacity = 0.50;
    public double CalendarLogoShadowBlur => _t.CalendarLogoShadowBlur;
    public const double CalendarPosterEdgeBlur = 12;
    public const double CalendarPosterEdgeBrightness = 0.55;
    public const double CalendarWeekdayOpacity = 0.75;
    public const double CalendarEmptyIconOpacity = 0.50;
    public const double CalendarPickerOriginOpacity = 0.07;
    public double LogoSlotMaxHeight => _t.LogoSlotMaxHeight;
    public double FocusLine => _t.FocusLine;
    public double FocusOffset => _t.FocusOffset;
    public double FocusReach => _t.FocusReach;
    public double CardRadius => _t.CardRadius;
    public double PosterRadius => _t.PosterRadius;
    public double DialogWidth => _t.DialogWidth;
    public double DialogPadding => _t.DialogPadding;
    public double DialogInnerWidth => _t.DialogInnerWidth;
    public double DialogInnerMaxHeight => _t.DialogInnerMaxHeight;
    public double DialogButtonWidth(int buttonCount) =>
        BaleCoreLayout.DialogButtonWidth(_t.DialogInnerWidth, _t.GapMedium, _t.Platform.Step, buttonCount);

    public double DialogRadius => _t.DialogRadius;
    public double PanelRadius => _t.PanelRadius;
    public double FloatingSurfaceShadowOffsetY => _t.FloatingSurfaceShadowOffsetY;
    public double FloatingSurfaceShadowBlur => _t.FloatingSurfaceShadowBlur;
    // ui-tokens.yaml tokens.artwork_text_shadow (owner 12-08): text and icons drawn straight on artwork or video.
    public double ArtworkTextShadowOffsetY => Snap(0.5 * Unit);
    public double ArtworkTextShadowBlur => Snap(1.5 * Unit);
    public double ArtworkTextShadowContactBlur => Snap(0.5 * Unit);
    // ui-tokens.yaml tokens.rating_box, B.1 "Ratings on the metadata line" (owner 12-08); colours in LayoutColors.Rating.
    public double RatingBoxHeight => Snap(7 * Unit);
    public double RatingBoxPaddingX => Snap(2 * Unit);
    public double RatingBoxRadius => Snap(1.5 * Unit);
    public double RatingBoxOutline => Snap(0.5 * Unit);
    public double PillRadius => _t.PillRadius;
    // A tab pill's radius is exactly half its height: UWP turns a larger radius into an oval.
    public double TabRadius => _t.TabRadius;
    public double ButtonRadius => _t.ButtonRadius;
    public double RingRadius => _t.RingRadius;
    public double PosterRingRadius => _t.PosterRingRadius;
    public double MenuPanelWidth => _t.MenuPanelWidth;
    public double MenuPanelPadding => _t.MenuPanelPadding;
    public double MenuPanelInnerWidth => _t.MenuPanelInnerWidth;
    public double MenuHeaderHeight => _t.MenuHeaderHeight;
    public double MenuHeaderTopInset => _t.MenuHeaderTopInset;
    public double MenuPanelLeft => _t.MenuPanelLeft;
    public double MenuPanelBottom => _t.MenuPanelBottom;
    public double SafeLeft => _t.SafeLeft;
    public double SafeRight => _t.SafeRight;
    public double SafeTop => _t.SafeTop;
    public double SafeBottom => _t.SafeBottom;
    public double ContentLeft => _t.ContentLeft;
    public double ContentRight => _t.ContentRight;
    public double ContentWidth => _t.ContentWidth;
    public CardSlots Poster { get; }
    public CardSlots Wide { get; }
    public CardSlots Cast { get; }
    public CardSlots CalendarWide { get; }
    public double CalendarRowHeight => _t.CalendarRowHeight;
    public FirstRowHeights Rows { get; }
    public double FirstRowLine => _t.FirstRowLine;
    // B.2 G1 aligns the title with the logo slot and the second poster row with the landing artwork.
    public LayoutBand GridTitleLine => _t.GridTitleLine.ToManaged();
    public double GridFirstArtTop => _t.GridFirstArtTop;
    public LayoutBand GridTopFade => _t.GridTopFade.ToManaged();
    public double GridSecondArtTop => _t.GridSecondArtTop;
    public double GridRowPitch => _t.GridRowPitch;
    public double GridShelfLabelMaxWidth => Math.Floor(ContentWidth * 0.4 / Platform.Step) * Platform.Step;
    public const double GridSectionDimOpacity = 0.35;
    public double GridRowGap => _t.GridRowGap;

    // B.2.7 (x-personP2): centre the pills on the landing heading line, then use the landing's art line.
    public double PersonFilterTop => _t.PersonFilterTop;
    public double PersonFirstArtTop => _t.PersonFirstArtTop;

    public double EmptyMessageHeight => _t.EmptyMessageHeight;
    public double EmptyCentreX => _t.EmptyCentreX;
    public double EmptyCentreY => _t.EmptyCentreY;
    public double SearchHeaderTop => _t.SearchHeaderTop;
    // B.2.8, settings_frame and settings_cat in ui-layout-pages.py.
    public double SettingsChoicePanelWidth => _t.SettingsChoicePanelWidth;
    public double SettingsCategoryWidth => _t.SettingsCategoryWidth;
    public const int SettingsDescriptionLines = 2;
    public double SettingsDescriptionHeight => _t.SettingsDescriptionHeight;
    public double SettingsSubtitlePreviewHeight => _t.SettingsSubtitlePreviewHeight;
    public const double SettingsLockedOpacity = 0.40;
    public const double SettingsLockedFocusedOpacity = 0.55;

    public double SearchFieldWidth => _t.SearchFieldWidth;

    public double LandingViewportHeight => _t.LandingViewportHeight;

    // A pinned rail starts on the first-row line, so its footprint and gap must fill the rest of the screen.
    public double PinnedRowMinimumHeight => _t.PinnedRowMinimumHeight;
    public double LandingRowInnerHeight(double restingHeight) =>
        Math.Max(restingHeight, _t.PinnedRowMinimumHeight);

    public InfoBoxLayout InfoBox { get; }
    public BackdropLayout Backdrop { get; }

    public double Snap(double value) => BaleCoreLayout.Snap(value, _t.Platform.Step);

    public double AzColumnWidth => _t.AzColumnWidth;
    public double AzColumnLeft => _t.AzColumnLeft;
    public LayoutBand AzColumnBand => _t.AzColumnBand.ToManaged();
    public double AzScrimStart => _t.AzScrimStart;
    public double AzChipRadius => _t.AzChipRadius;
    public LayoutText AzHighlightText => _t.AzHighlightText.ToManaged();
    public LayoutText AzAdjacentText => _t.AzAdjacentText.ToManaged();
    public LayoutText AzNearText => _t.AzNearText.ToManaged();
    public LayoutText AzRestText => _t.AzRestText.ToManaged();
    public const double AzGlyphBox = 0.72;
    public static TimeSpan AzFadeDuration => TimeSpan.FromMilliseconds(150);
    public static TimeSpan AzMagnificationDuration => TimeSpan.FromMilliseconds(100);
}
