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
    public double LoadingMarkZone => 20 * Unit;
    public double LoadingMarkInline => 8 * Unit;
    public double LoadingMarkZoneOutline => Unit;
    public double LoadingMarkInlineOutline => Math.Max(Unit / 2, Snap(LoadingMarkInline / 20));

    public const int LoadingBarMilliseconds = 1400;
    public const double PlayerStartSegmentFraction = 0.30;
    public const double PlayerStartTrackOpacity = 0.20;
    public double PlayerStartBarHeight => 2 * Unit;
    public double PlayerStartBlur => 4 * Unit;
    public double PlayerStartLogoHeight => 40 * Unit;

    public const double AppStartTrackOpacity = 0.12;
    public const double AppStartSegmentFraction = 0.40;
    public double AppStartBarWidth => 48 * Unit;
    public double AppStartBarHeight => Unit;
    public double AppStartWordmarkOffset => 8 * Unit;
    public double AppStartBarOffset => 16 * Unit;

    // Inter Variable, the bundled UI font (src/Bale.Xbox/Assets/Fonts/InterVariable.ttf), in font units from its head,
    // hhea and OS/2 tables; LayoutTokensTests reads the file and checks them. The variable font's MVAR varies only the
    // x-height, and only along the optical-size axis above its default of 14, so these hold for every weight.
    public const int InterUnitsPerEm = 2048;
    public const int InterCapHeightUnits = 1490; // OS/2 sCapHeight, 0.728 em
    public const int InterXHeightUnits = 1118; // OS/2 sxHeight, 0.546 em
    public const int InterAscentUnits = 1984; // hhea, OS/2 typo and OS/2 win ascender
    public const int InterDescentUnits = 494; // the same tables' descender, as a positive value
    private const double InterCapHeightEm = (double)InterCapHeightUnits / InterUnitsPerEm;
    private const double InterXHeightEm = (double)InterXHeightUnits / InterUnitsPerEm;
    private const double InterAscentEm = (double)InterAscentUnits / InterUnitsPerEm;
    private const double InterDescentEm = (double)InterDescentUnits / InterUnitsPerEm;

    public LayoutTokens(LayoutPlatform platform)
    {
        ArgumentOutOfRangeException.ThrowIfNegativeOrZero(platform.Width);
        ArgumentOutOfRangeException.ThrowIfNegativeOrZero(platform.Height);
        ArgumentOutOfRangeException.ThrowIfNegativeOrZero(platform.Step);
        ArgumentOutOfRangeException.ThrowIfNegative(platform.SafeSide);
        ArgumentOutOfRangeException.ThrowIfNegative(platform.SafeTop);
        if (!double.IsFinite(platform.Width) || !double.IsFinite(platform.Height)
            || !double.IsFinite(platform.Step) || !double.IsFinite(platform.SafeSide)
            || !double.IsFinite(platform.SafeTop))
        {
            throw new ArgumentException("Canvas dimensions, insets and step must be finite.", nameof(platform));
        }

        Platform = platform;
        Unit = platform.Height / 270;
        SafeLeft = Snap(platform.SafeSide);
        SafeRight = Snap(platform.Width - platform.SafeSide);
        SafeTop = Snap(platform.SafeTop);
        SafeBottom = Snap(platform.Height - platform.SafeTop);
        ContentLeft = SafeLeft + FocusReach;
        ContentRight = SafeRight - FocusReach;

        Poster = Fit(44, PosterAspect);
        Wide = Fit(96, WideAspect);
        Cast = Fit(44, CastAspect, squarePhoto: true);
        CalendarWide = Fit(72, WideAspect);

        double heading = Heading.LineHeight + GapMedium;
        double caption = GapSmall + Body.LineHeight;
        Rows = new FirstRowHeights(
            heading + Poster.Height + caption,
            heading + Wide.Height + caption,
            TabHeight + GapMedium + Wide.Height + caption,
            heading + Cast.Height + caption + Caption.LineHeight);
        CalendarRowHeight = heading + CalendarWide.Height + caption + Caption.LineHeight;
        FirstRowLine = SafeBottom - Rows.Tallest;

        LayoutBand buttons = BandEndingAt(FirstRowLine - GapLarge, ButtonHeight);
        LayoutBand details = BandEndingAt(buttons.Top - GapMedium, Body.LineHeight);
        LayoutBand synopsis = BandEndingAt(details.Top - GapSmall, SynopsisLines * Body.LineHeight);
        LayoutBand metadata = BandEndingAt(synopsis.Top - GapSmall, Body.LineHeight);
        double logoBottom = metadata.Top - GapMedium;
        double logoAvailable = logoBottom - (TopBarBottom + GapMedium);
        double logoHeight = SnapToCanvasAndUnit(Math.Clamp(logoAvailable, 0, 40 * Unit));
        InfoBox = new InfoBoxLayout(BandEndingAt(logoBottom, logoHeight), metadata, synopsis, details, buttons,
            Snap(ContentWidth / 2));

        Backdrop = new BackdropLayout(
            FirstRowLine + 4 * GapMedium,
            ContentLeft + Snap(ContentWidth / 4),
            ContentLeft + Snap(ContentWidth / 2),
            ContentLeft + Snap(3 * ContentWidth / 4),
            details.Top,
            FirstRowLine);
    }

    public LayoutPlatform Platform { get; }
    public double Unit { get; }
    public static LayoutTokens Xbox { get; } = new(LayoutPlatform.Xbox);

    public double LogoMaxWidth => Snap(ContentWidth * 0.4);
    public double BackdropLeft => Backdrop.OpaqueThroughX;
    public double BackdropWidth => Platform.Width - BackdropLeft;
    public double ProgressHeight => Scale(1.5);
    public double ProgressInset => GapMedium;
    // Mixed-case labels centre on their optical centre, halfway between the middle of the capitals and the middle of the
    // lowercase (ui-spec §B.1). A label's normal line box has its baseline one ascender below the top, so its centre lies
    // (ascender - descender) / 2 above the baseline; the optical centre lies lower than that centre by the difference, so
    // the box is lifted by it. A bottom margin moves a centred box by half its size, hence twice the lift, snapped down.
    public double LabelOpticalCentreAboveBaseline => (InterCapHeightEm + InterXHeightEm) / 4 * Body.Size;
    public double LabelBoxLift => ((InterAscentEm - InterDescentEm) / 2 - (InterCapHeightEm + InterXHeightEm) / 4) * Body.Size;
    public double ButtonLabelMarginBottom => Snap(2 * LabelBoxLift);
    // The icon box is the body text size, so the glyph sits near the label's cap height (ui-spec §B.1).
    public double ButtonIconSize => Body.Size;
    public double WatchBadgeSize => Scale(10);
    public double WatchCheckSize => Body.Size;
    public double ButtonGap => GapSmall;
    public double SeasonRailGap => GapMedium - FocusReach;
    public double HeadingRailTop => Heading.LineHeight + RowHeaderToViewport;
    public double DetailLeadGap => FirstRowLine - InfoBox.Buttons.Bottom;
    public double EpisodeRailHeight => FocusReach + Wide.Height + GapSmall + Body.LineHeight;
    public double RowHeaderToViewport => GapMedium - FocusReach;

    public double GapSmall => Scale(4);
    public double GapMedium => Scale(8);
    public double GapLarge => Scale(12);
    public LayoutText Caption => new(Scale(5), Scale(8));
    public LayoutText Body => new(Scale(6), Scale(8));
    public LayoutText Heading => new(Scale(8), Scale(10));
    public LayoutText PageTitle => new(Scale(12), Scale(14));
    public LayoutText DialogTitle => new(Scale(10), Scale(12));
    public double ButtonHeight => Scale(20);
    // Menu and picker rows (ui-spec §B.3): one line, 20u, without details; two lines, 24u, with the choice over its details.
    public double MenuRowHeight => ButtonHeight;
    public double MenuDetailRowHeight => Scale(24);
    public double MenuRowHeightFor(bool hasDetails) => hasDetails ? MenuDetailRowHeight : MenuRowHeight;
    // A focused row is a pill: its radius is half its height.
    public double MenuRowRadius(double rowHeight) => Snap(rowHeight / 2);
    // A capped list's hint is half of the row it cuts.
    public double MenuHint(double cutRowHeight) => Snap(cutRowHeight / 2);
    public double TabHeight => Scale(14);
    public double PillHeight => TabHeight;
    public double TopBarHeight => TabHeight;
    public double TopBarIconSize => Scale(8);
    public double TopBarLabelGap => Scale(3);
    public double TopBarLabelEndPadding => Scale(6);
    public double TopBarMarkHeight => Scale(0.75);
    public double TopBarCursor => Scale(1);
    public double TopBarWordmarkShadowBlur => Scale(1.5);
    public const int TopBarFadeMilliseconds = 150;
    public double TopBarBottom => SafeTop + TopBarHeight;
    public LayoutBand InfoBoxTopFade => new(TopBarBottom, InfoBox.Logo.Top);
    public double CalendarHeaderTop => TopBarBottom + GapMedium;
    public double CalendarStripTop => CalendarHeaderTop + TabHeight + GapSmall;
    public double CalendarGridTop => CalendarStripTop + CalendarDayHeight + GapLarge;
    public double CalendarGridPitch => Wide.Height + GapSmall + Body.LineHeight + Caption.LineHeight + GapMedium;
    public double CalendarDayWidth => Scale(14) + 2 * Scale(6);
    public double CalendarDayHeight => TabHeight + GapSmall;
    public double CalendarTodayWidth => Scale(6);
    public double CalendarTodayHeight => Scale(0.75);
    public double CalendarTodayBottom => Scale(1.5);
    public double CalendarEmptyIconSize => Scale(12);
    public double CalendarPickerCellWidth => Scale(18);
    public double CalendarPickerCellGap => Scale(2);
    public double CalendarPickerWidth => 7 * CalendarPickerCellWidth + 6 * CalendarPickerCellGap + 2 * GapSmall;
    public double CalendarTriangleWidth => 3.6 * Unit;
    public double CalendarTriangleHeight => Scale(2);
    public double CalendarTriangleOffset => Unit / 3;
    public const double CalendarLogoWidth = 0.70;
    public const double CalendarLogoHeight = 0.60;
    public const double CalendarLogoPosterBlur = 16;
    public const double CalendarLogoPosterBrightness = 0.40;
    public const double CalendarLogoShadowOpacity = 0.50;
    public double CalendarLogoShadowBlur => 1.5 * Unit;
    public const double CalendarPosterEdgeBlur = 12;
    public const double CalendarPosterEdgeBrightness = 0.55;
    public const double CalendarWeekdayOpacity = 0.75;
    public const double CalendarEmptyIconOpacity = 0.50;
    public const double CalendarPickerOriginOpacity = 0.07;
    public double LogoSlotMaxHeight => Scale(40);
    public double FocusLine => Scale(1);
    public double FocusOffset => Scale(2);
    public double FocusReach => FocusLine + FocusOffset;
    public double CardRadius => Scale(6);
    public double PosterRadius => Scale(3);
    public double DialogWidth => Snap(ContentWidth / 2);
    public double DialogPadding => GapLarge;
    public double DialogInnerWidth => DialogWidth - 2 * DialogPadding;
    public double DialogInnerMaxHeight => SafeBottom - SafeTop - 2 * DialogPadding;
    public double DialogButtonWidth(int buttonCount)
    {
        ArgumentOutOfRangeException.ThrowIfNegativeOrZero(buttonCount);
        return buttonCount == 1 ? Snap(DialogInnerWidth / 2)
            : Snap((DialogInnerWidth - (buttonCount - 1) * GapMedium) / buttonCount);
    }

    public double DialogRadius => Scale(8);
    public double PanelRadius => DialogRadius;
    public double FloatingSurfaceShadowOffsetY => Scale(6);
    public double FloatingSurfaceShadowBlur => Scale(20);
    public double PillRadius => Snap(PillHeight / 2);
    // A tab pill's radius is exactly half its height: UWP turns a larger radius into an oval.
    public double TabRadius => TabHeight / 2;
    public double ButtonRadius => Snap(ButtonHeight / 2);
    public double RingRadius => CardRadius + FocusOffset;
    public double PosterRingRadius => PosterRadius + FocusOffset;
    public double MenuPanelWidth => Scale(128);
    public double MenuPanelPadding => GapSmall;
    public double MenuPanelInnerWidth => MenuPanelWidth - 2 * MenuPanelPadding;
    public double MenuHeaderHeight => Heading.LineHeight + GapMedium;
    public double MenuHeaderTopInset => GapSmall / 2;
    public double MenuPanelLeft => ContentRight - MenuPanelWidth;
    public double MenuPanelBottom => InfoBox.Buttons.Bottom;
    public double SafeLeft { get; }
    public double SafeRight { get; }
    public double SafeTop { get; }
    public double SafeBottom { get; }
    public double ContentLeft { get; }
    public double ContentRight { get; }
    public double ContentWidth => ContentRight - ContentLeft;
    public CardSlots Poster { get; }
    public CardSlots Wide { get; }
    public CardSlots Cast { get; }
    public CardSlots CalendarWide { get; }
    public double CalendarRowHeight { get; }
    public FirstRowHeights Rows { get; }
    public double FirstRowLine { get; }
    // B.2 G1 aligns the title with the logo slot and the second poster row with the landing artwork.
    public LayoutBand GridTitleLine => BandEndingAt(InfoBox.Logo.Bottom, PageTitle.LineHeight);
    public double GridFirstArtTop => GridTitleLine.Bottom + GapLarge;
    public LayoutBand GridTopFade => new(GridTitleLine.Bottom, GridFirstArtTop);
    public double GridSecondArtTop => FirstRowLine + Heading.LineHeight + GapMedium;
    public double GridRowPitch => GridSecondArtTop - GridFirstArtTop;
    public double GridRowGap => GridRowPitch - (Poster.Height + GapSmall + Body.LineHeight);

    // B.2.7 (x-personP2): centre the pills on the landing heading line, then use the landing's art line.
    public double PersonFilterTop => FirstRowLine - (PillHeight - Heading.LineHeight) / 2;
    public double PersonFirstArtTop => FirstRowLine + Heading.LineHeight + GapMedium;

    public double EmptyMessageHeight => Heading.LineHeight + GapSmall + Caption.LineHeight;
    public double EmptyCentreX => Platform.Width / 2;
    public double EmptyCentreY => Platform.Height / 2;
    public double SearchHeaderTop => TopBarBottom + GapLarge;
    // B.2.8, settings_frame and settings_cat in ui-layout-pages.py.
    public double SettingsChoicePanelWidth => Snap(ContentWidth / 3);
    public double SettingsCategoryWidth => ContentWidth / 4;
    public const int SettingsDescriptionLines = 2;
    public double SettingsDescriptionHeight => SettingsDescriptionLines * Caption.LineHeight;
    public double SettingsSubtitlePreviewHeight => 2 * ButtonHeight;
    public const double SettingsLockedOpacity = 0.40;
    public const double SettingsLockedFocusedOpacity = 0.55;

    public double SearchFieldWidth => Snap(ContentWidth / 2);

    public double LandingViewportHeight => Platform.Height - FirstRowLine;

    // A pinned rail starts on the first-row line, so its footprint and gap must fill the rest of the screen.
    public double PinnedRowMinimumHeight => LandingViewportHeight - GapMedium;
    public double LandingRowInnerHeight(double restingHeight) =>
        Math.Max(restingHeight, PinnedRowMinimumHeight);

    public InfoBoxLayout InfoBox { get; }
    public BackdropLayout Backdrop { get; }

    public double Snap(double value) => Math.Floor(value / Platform.Step) * Platform.Step;

    public double AzColumnWidth => Scale(20);
    public double AzColumnLeft => ContentRight - AzColumnWidth;
    public LayoutBand AzColumnBand => new(GridFirstArtTop, SafeBottom);
    public double AzScrimStart => Poster.LeftPositions[Math.Max(0, Poster.Count - 2)];
    public double AzChipRadius => Scale(7);
    public LayoutText AzHighlightText => new(Scale(12), Scale(14));
    public LayoutText AzAdjacentText => new(Scale(8), Scale(10));
    public LayoutText AzNearText => new(Scale(6), Scale(8));
    public LayoutText AzRestText => new(Scale(5), Scale(5));
    public const double AzGlyphBox = 0.72;
    public static TimeSpan AzFadeDuration => TimeSpan.FromMilliseconds(150);
    public static TimeSpan AzMagnificationDuration => TimeSpan.FromMilliseconds(100);

    private double Scale(double units) => Snap(units * Unit);

    private double SnapToCanvasAndUnit(double value) => Snap(Math.Floor(value / Unit) * Unit);

    private static LayoutBand BandEndingAt(double bottom, double height) => new(bottom - height, bottom);

    private CardSlots Fit(double minimumUnits, double aspect, bool squarePhoto = false)
    {
        double minimum = Scale(minimumUnits);
        double gap = GapMedium;
        if (minimum <= 0 || ContentWidth < minimum)
        {
            throw new ArgumentException("Canvas and safe insets leave too little room for a card.");
        }

        int count = (int)Math.Floor((ContentWidth + gap) / (minimum + gap));
        double width = Snap((ContentWidth - (count - 1) * gap) / count);
        double height = squarePhoto ? SnapToCanvasAndUnit(width) : Snap(width * (1 / aspect));
        double artworkWidth = squarePhoto ? height : width;
        double artworkLeftOffset = Snap((width - artworkWidth) / 2);
        double pitch = width + gap;
        double unused = ContentWidth - (count * width + (count - 1) * gap);
        // An odd leftover step cannot be split exactly in the platform's authoring grid.
        double left = ContentLeft + Snap(unused / 2);
        double[] positions = new double[count];
        for (int i = 0; i < count; i++)
        {
            positions[i] = left + i * pitch;
        }

        return new CardSlots(minimum, width, height, pitch, artworkWidth, artworkLeftOffset, Array.AsReadOnly(positions));
    }
}
