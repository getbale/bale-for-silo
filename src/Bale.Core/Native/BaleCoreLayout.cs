using System.Runtime.InteropServices;
using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Native;

// Allocation-free C ABI for TV layout tokens and formulas (native/bale-core/src/abi_layout.rs).

[StructLayout(LayoutKind.Sequential)]
internal struct NativeLayoutPlatform
{
    public double Width;
    public double Height;
    public double SafeSide;
    public double SafeTop;
    public double Step;

    public static NativeLayoutPlatform From(LayoutPlatform platform) => new()
    {
        Width = platform.Width,
        Height = platform.Height,
        SafeSide = platform.SafeSide,
        SafeTop = platform.SafeTop,
        Step = platform.Step,
    };
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeLayoutText
{
    public double Size;
    public double LineHeight;

    public readonly LayoutText ToManaged() => new(Size, LineHeight);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeLayoutBand
{
    public double Top;
    public double Bottom;

    public readonly LayoutBand ToManaged() => new(Top, Bottom);

    public static NativeLayoutBand From(LayoutBand band) => new() { Top = band.Top, Bottom = band.Bottom };
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeInfoBoxLayout
{
    public NativeLayoutBand Logo;
    public NativeLayoutBand Metadata;
    public NativeLayoutBand Synopsis;
    public NativeLayoutBand Details;
    public NativeLayoutBand Buttons;
    public double SynopsisWidth;

    public readonly InfoBoxLayout ToManaged() => new(
        Logo.ToManaged(),
        Metadata.ToManaged(),
        Synopsis.ToManaged(),
        Details.ToManaged(),
        Buttons.ToManaged(),
        SynopsisWidth);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCardSlots
{
    public double MinimumWidth;
    public double Width;
    public double Height;
    public double Pitch;
    public double ArtworkWidth;
    public double ArtworkLeftOffset;
    public double FirstLeft;
    public int Count;
    private int _pad;

    public readonly CardSlots ToManaged()
    {
        double[] positions = new double[Count];
        BaleCoreLayout.FillCardPositions(FirstLeft, Pitch, positions);
        return new CardSlots(MinimumWidth, Width, Height, Pitch, ArtworkWidth, ArtworkLeftOffset, Array.AsReadOnly(positions));
    }
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFirstRowHeights
{
    public double Poster;
    public double Wide;
    public double Episodes;
    public double Cast;

    public readonly FirstRowHeights ToManaged() => new(Poster, Wide, Episodes, Cast);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeBackdropLayout
{
    public double Height;
    public double OpaqueThroughX;
    public double MiddleScrimX;
    public double ClearFromX;
    public double ClearThroughY;
    public double RowScrimY;

    public readonly BackdropLayout ToManaged() => new(
        Height, OpaqueThroughX, MiddleScrimX, ClearFromX, ClearThroughY, RowScrimY);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeLayoutTokensTable
{
    public NativeLayoutPlatform Platform;
    public double Unit;

    public double LoadingMarkZone;
    public double LoadingMarkInline;
    public double LoadingMarkZoneOutline;
    public double LoadingMarkInlineOutline;
    public double PlayerStartBarHeight;
    public double PlayerStartBlur;
    public double PlayerStartLogoHeight;
    public double AppStartBarWidth;
    public double AppStartBarHeight;
    public double AppStartWordmarkOffset;
    public double AppStartBarOffset;

    public double SafeLeft;
    public double SafeRight;
    public double SafeTop;
    public double SafeBottom;
    public double ContentLeft;
    public double ContentRight;
    public double ContentWidth;

    public double GapSmall;
    public double GapMedium;
    public double GapLarge;
    public NativeLayoutText Caption;
    public NativeLayoutText Body;
    public NativeLayoutText Heading;
    public NativeLayoutText PageTitle;
    public NativeLayoutText DialogTitle;

    public double ButtonHeight;
    public double MenuRowHeight;
    public double MenuDetailRowHeight;
    public double TabHeight;
    public double PillHeight;
    public double TopBarHeight;
    public double TopBarIconSize;
    public double TopBarLabelGap;
    public double TopBarLabelEndPadding;
    public double TopBarMarkHeight;
    public double TopBarCursor;
    public double TopBarWordmarkShadowBlur;
    public double TopBarBottom;

    public double LogoSlotMaxHeight;
    public double FocusLine;
    public double FocusOffset;
    public double FocusReach;
    public double CardRadius;
    public double PosterRadius;
    public double DialogWidth;
    public double DialogPadding;
    public double DialogInnerWidth;
    public double DialogInnerMaxHeight;
    public double DialogRadius;
    public double PanelRadius;
    public double FloatingSurfaceShadowOffsetY;
    public double FloatingSurfaceShadowBlur;
    public double PillRadius;
    public double TabRadius;
    public double ButtonRadius;
    public double RingRadius;
    public double PosterRingRadius;

    public double MenuPanelWidth;
    public double MenuPanelPadding;
    public double MenuPanelInnerWidth;
    public double MenuHeaderHeight;
    public double MenuHeaderTopInset;
    public double MenuPanelLeft;
    public double MenuPanelBottom;

    public NativeCardSlots Poster;
    public NativeCardSlots Wide;
    public NativeCardSlots Cast;
    public NativeCardSlots CalendarWide;
    public double CalendarRowHeight;
    public NativeFirstRowHeights Rows;
    public double FirstRowLine;
    public NativeInfoBoxLayout InfoBox;
    public NativeLayoutBand InfoBoxTopFade;
    public NativeBackdropLayout Backdrop;

    public double LogoMaxWidth;
    public double BackdropLeft;
    public double BackdropWidth;
    public double ProgressHeight;
    public double ProgressInset;
    public double LabelOpticalCentreAboveBaseline;
    public double LabelBoxLift;
    public double ButtonLabelMarginBottom;
    public double ButtonIconSize;
    public double WatchBadgeSize;
    public double WatchCheckSize;
    public double ButtonGap;
    public double SeasonRailGap;
    public double HeadingRailTop;
    public double DetailLeadGap;
    public double EpisodeRailHeight;
    public double RowHeaderToViewport;

    public double CalendarHeaderTop;
    public double CalendarStripTop;
    public double CalendarGridTop;
    public double CalendarGridPitch;
    public double CalendarDayWidth;
    public double CalendarDayHeight;
    public double CalendarTodayWidth;
    public double CalendarTodayHeight;
    public double CalendarTodayBottom;
    public double CalendarEmptyIconSize;
    public double CalendarPickerCellWidth;
    public double CalendarPickerCellGap;
    public double CalendarPickerWidth;
    public double CalendarTriangleWidth;
    public double CalendarTriangleHeight;
    public double CalendarTriangleOffset;
    public double CalendarLogoShadowBlur;

    public NativeLayoutBand GridTitleLine;
    public double GridFirstArtTop;
    public NativeLayoutBand GridTopFade;
    public double GridSecondArtTop;
    public double GridRowPitch;
    public double GridRowGap;

    public double PersonFilterTop;
    public double PersonFirstArtTop;

    public double EmptyMessageHeight;
    public double EmptyCentreX;
    public double EmptyCentreY;

    public double SearchHeaderTop;
    public double SearchFieldWidth;

    public double SettingsChoicePanelWidth;
    public double SettingsCategoryWidth;
    public double SettingsDescriptionHeight;
    public double SettingsSubtitlePreviewHeight;

    public double LandingViewportHeight;
    public double PinnedRowMinimumHeight;

    public double AzColumnWidth;
    public double AzColumnLeft;
    public NativeLayoutBand AzColumnBand;
    public double AzScrimStart;
    public double AzChipRadius;
    public NativeLayoutText AzHighlightText;
    public NativeLayoutText AzAdjacentText;
    public NativeLayoutText AzNearText;
    public NativeLayoutText AzRestText;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeEdgeRamp
{
    public double Opaque;
    public double Clear;
    public double BandStart;
    public double BandEnd;
    public byte HasValue;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;
    private byte _pad5;
    private byte _pad6;

    public readonly EdgeRamp? ToManaged() =>
        HasValue != 0 ? new EdgeRamp(Opaque, Clear, BandStart, BandEnd) : null;

    public static NativeEdgeRamp From(EdgeRamp? ramp) => ramp is { } r
        ? new() { Opaque = r.Opaque, Clear = r.Clear, BandStart = r.BandStart, BandEnd = r.BandEnd, HasValue = 1 }
        : default;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeEdgeFadeMask
{
    public double Extent;
    public NativeEdgeRamp Start;
    public NativeEdgeRamp End;
    public byte Vertical;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;
    private byte _pad5;
    private byte _pad6;

    public readonly EdgeFadeMask ToManaged() =>
        new(Vertical != 0, Extent, Start.ToManaged(), End.ToManaged());

    public static NativeEdgeFadeMask From(EdgeFadeMask mask) => new()
    {
        Extent = mask.Extent,
        Start = NativeEdgeRamp.From(mask.Start),
        End = NativeEdgeRamp.From(mask.End),
        Vertical = Convert.ToByte(mask.Vertical),
    };
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeOverlayMenuLayout
{
    public double Left;
    public double Top;
    public double Width;
    public double Height;
    public double RowsHeight;
    public int WholeRows;
    public byte IsCapped;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;

    public readonly OverlayMenuLayout ToManaged() =>
        new(Left, Top, Width, Height, RowsHeight, WholeRows, IsCapped != 0);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeOverlayMenuViewport
{
    public double Offset;
    public double Height;
    public double HintAbove;
    public double HintBelow;
    public int FirstRow;
    private int _pad;

    public readonly OverlayMenuViewport ToManaged() =>
        new(FirstRow, Offset, Height, HintAbove, HintBelow);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeAzColumnRow
{
    public double Top;
    public NativeLayoutText Text;

    public readonly AzColumnRow ToManaged() => new(Top, Text.ToManaged());
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeTopBarTabState
{
    public double PillOpacity;
    public double IconOpacity;
    public byte Current;
    public byte Expanded;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;
    private byte _pad5;

    public readonly TopBarTabState ToManaged() =>
        new(Current != 0, Expanded != 0, PillOpacity, IconOpacity);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeTopBarMark
{
    public double X;
    public double Y;
    public double Width;
    public double Height;

    public readonly TopBarMark ToManaged() => new(X, Y, Width, Height);
}

internal static unsafe class BaleCoreLayout
{
    private const string Library = "bale_native";
    private const uint AbiVersion = 1;

    private const int LayoutOk = 0;
    private const int ErrInvalidWidth = 1;
    private const int ErrInvalidHeight = 2;
    private const int ErrInvalidStep = 3;
    private const int ErrInvalidSafeSide = 4;
    private const int ErrInvalidSafeTop = 5;
    private const int ErrNonFinite = 6;
    private const int ErrTooLittleRoom = 7;

    static BaleCoreLayout()
    {
        if (bale_core_layout_abi_version() != AbiVersion)
            throw new InvalidOperationException("bale_core layout ABI does not match Bale.Core.");
    }

    internal static NativeLayoutTokensTable ComputeTokens(LayoutPlatform platform)
    {
        NativeLayoutTokensTable table = default;
        var status = bale_core_layout_tokens_compute(NativeLayoutPlatform.From(platform), &table);
        return status switch
        {
            LayoutOk => table,
            ErrInvalidWidth => throw new ArgumentOutOfRangeException("platform.Width", platform.Width, "Width must be positive."),
            ErrInvalidHeight => throw new ArgumentOutOfRangeException("platform.Height", platform.Height, "Height must be positive."),
            ErrInvalidStep => throw new ArgumentOutOfRangeException("platform.Step", platform.Step, "Step must be positive."),
            ErrInvalidSafeSide => throw new ArgumentOutOfRangeException("platform.SafeSide", platform.SafeSide, "SafeSide must be non-negative."),
            ErrInvalidSafeTop => throw new ArgumentOutOfRangeException("platform.SafeTop", platform.SafeTop, "SafeTop must be non-negative."),
            ErrNonFinite => throw new ArgumentException("Canvas dimensions, insets and step must be finite.", nameof(platform)),
            ErrTooLittleRoom => throw new ArgumentException("Canvas and safe insets leave too little room for a card."),
            _ => throw new InvalidOperationException($"bale_core rejected layout token computation ({status})."),
        };
    }

    internal static void FillCardPositions(double firstLeft, double pitch, double[] positions)
    {
        if (positions.Length == 0) return;
        fixed (double* ptr = positions)
            bale_core_layout_fill_positions(firstLeft, pitch, ptr, positions.Length);
    }

    internal static double Snap(double value, double step) => bale_core_layout_snap(value, step);

    internal static double DialogButtonWidth(double dialogInnerWidth, double gapMedium, double step, int buttonCount)
    {
        double result = 0;
        var status = bale_core_layout_dialog_button_width(dialogInnerWidth, gapMedium, step, buttonCount, &result);
        if (status == LayoutOk) return result;
        if (status == 1) throw new ArgumentOutOfRangeException(nameof(buttonCount), buttonCount, "buttonCount must be positive.");
        throw new InvalidOperationException($"bale_core rejected dialog button width computation ({status}).");
    }

    internal static uint? AccentParse(string? value)
    {
        if (value is null) return null;
        uint argb = 0;
        fixed (char* ptr = value)
        {
            return bale_core_layout_accent_parse(ptr, value.Length, &argb) != 0 ? argb : null;
        }
    }

    internal static uint AccentFromServerColor(string? value)
    {
        if (value is null) return bale_core_layout_accent_from_server_color(null, -1);
        fixed (char* ptr = value)
            return bale_core_layout_accent_from_server_color(ptr, value.Length);
    }

    internal static uint AccentTextFromServerColor(string? value)
    {
        if (value is null) return bale_core_layout_accent_text_from_server_color(null, -1);
        fixed (char* ptr = value)
            return bale_core_layout_accent_text_from_server_color(ptr, value.Length);
    }

    internal static uint AccentBackdropFromServerColor(string? value)
    {
        if (value is null) return bale_core_layout_accent_backdrop_from_server_color(null, -1);
        fixed (char* ptr = value)
            return bale_core_layout_accent_backdrop_from_server_color(ptr, value.Length);
    }

    internal static double EdgeRampOpacity(double opaque, double clear, double position) =>
        bale_core_layout_edge_ramp_opacity(opaque, clear, position);

    internal static double EdgeFadeOpacity(EdgeFadeMask mask, double position)
    {
        var native = NativeEdgeFadeMask.From(mask);
        return bale_core_layout_edge_fade_opacity(&native, position);
    }

    internal static EdgeFadeMask EdgeFadeForRow(LayoutTokens tokens, double left, double width)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        var native = tokens.Native;
        return bale_core_layout_edge_fade_for_row(&native, left, width).ToManaged();
    }

    internal static EdgeFadeMask EdgeFadeForGrid(LayoutTokens tokens, double top, double height, bool alignedGrid)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        var native = tokens.Native;
        return bale_core_layout_edge_fade_for_grid(&native, top, height, Convert.ToByte(alignedGrid)).ToManaged();
    }

    internal static EdgeFadeMask EdgeFadeForGrid(LayoutTokens tokens, double top, double height, LayoutBand topFade)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        var native = tokens.Native;
        return bale_core_layout_edge_fade_for_grid_band(&native, top, height, NativeLayoutBand.From(topFade)).ToManaged();
    }

    internal static OverlayMenuLayout OverlayForDetail(
        LayoutTokens tokens, double openerBottom, IReadOnlyList<double> rowHeights, bool hasHeader, double dividerHeight)
    {
        var native = tokens.Native;
        var count = rowHeights.Count;
        if (rowHeights is double[] array)
        {
            fixed (double* ptr = array)
                return bale_core_layout_overlay_for_detail(&native, openerBottom, ptr, count, Convert.ToByte(hasHeader), dividerHeight).ToManaged();
        }
        Span<double> buffer = count <= 64 ? stackalloc double[count] : new double[count];
        for (int i = 0; i < count; i++) buffer[i] = rowHeights[i];
        fixed (double* ptr = buffer)
            return bale_core_layout_overlay_for_detail(&native, openerBottom, ptr, count, Convert.ToByte(hasHeader), dividerHeight).ToManaged();
    }

    internal static OverlayMenuLayout OverlayForCalendarFilter(
        LayoutTokens tokens, double openerBottom, IReadOnlyList<double> rowHeights, bool hasHeader)
    {
        var native = tokens.Native;
        var count = rowHeights.Count;
        if (rowHeights is double[] array)
        {
            fixed (double* ptr = array)
                return bale_core_layout_overlay_for_calendar_filter(&native, openerBottom, ptr, count, Convert.ToByte(hasHeader)).ToManaged();
        }
        Span<double> buffer = count <= 64 ? stackalloc double[count] : new double[count];
        for (int i = 0; i < count; i++) buffer[i] = rowHeights[i];
        fixed (double* ptr = buffer)
            return bale_core_layout_overlay_for_calendar_filter(&native, openerBottom, ptr, count, Convert.ToByte(hasHeader)).ToManaged();
    }

    internal static OverlayMenuLayout OverlayForCard(
        LayoutTokens tokens, double cardLeft, double cardTop, double cardWidth, IReadOnlyList<double> rowHeights)
    {
        var native = tokens.Native;
        var count = rowHeights.Count;
        if (rowHeights is double[] array)
        {
            fixed (double* ptr = array)
                return bale_core_layout_overlay_for_card(&native, cardLeft, cardTop, cardWidth, ptr, count).ToManaged();
        }
        Span<double> buffer = count <= 64 ? stackalloc double[count] : new double[count];
        for (int i = 0; i < count; i++) buffer[i] = rowHeights[i];
        fixed (double* ptr = buffer)
            return bale_core_layout_overlay_for_card(&native, cardLeft, cardTop, cardWidth, ptr, count).ToManaged();
    }

    internal static OverlayMenuViewport OverlayViewport(
        bool isCapped, double rowsHeight, LayoutTokens tokens, IReadOnlyList<double> rowHeights, int previousFirst, int focusedRow)
    {
        var step = tokens.Platform.Step;
        var count = rowHeights.Count;
        if (rowHeights is double[] array)
        {
            fixed (double* ptr = array)
                return bale_core_layout_overlay_viewport(Convert.ToByte(isCapped), rowsHeight, step, ptr, count, previousFirst, focusedRow).ToManaged();
        }
        Span<double> buffer = count <= 64 ? stackalloc double[count] : new double[count];
        for (int i = 0; i < count; i++) buffer[i] = rowHeights[i];
        fixed (double* ptr = buffer)
            return bale_core_layout_overlay_viewport(Convert.ToByte(isCapped), rowsHeight, step, ptr, count, previousFirst, focusedRow).ToManaged();
    }

    internal static AzColumnRow[] AzColumnRows(LayoutTokens tokens, int highlight)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(highlight);
        ArgumentOutOfRangeException.ThrowIfGreaterThanOrEqual(highlight, AzColumnLayout.EntryCount);
        var native = tokens.Native;
        Span<NativeAzColumnRow> buffer = stackalloc NativeAzColumnRow[AzColumnLayout.EntryCount];
        fixed (NativeAzColumnRow* ptr = buffer)
        {
            var status = bale_core_layout_az_column_rows(&native, highlight, ptr);
            if (status != LayoutOk)
                throw new InvalidOperationException($"bale_core rejected A-Z column layout ({status}).");
        }
        var rows = new AzColumnRow[AzColumnLayout.EntryCount];
        for (int i = 0; i < rows.Length; i++) rows[i] = buffer[i].ToManaged();
        return rows;
    }

    internal static TopBarTabState TopBarTabStateResolve(TopBarTab tab, TopBarTab? current, TopBarTab? focused, bool barFocused) =>
        bale_core_layout_top_bar_tab_state_resolve(
            (int)tab,
            current is { } c ? (int)c : -1,
            focused is { } f ? (int)f : -1,
            Convert.ToByte(barFocused)).ToManaged();

    internal static TopBarTab TopBarDestination(string? page, LibraryTabType? library)
    {
        int lib = library is { } l ? (int)l : -1;
        if (page is null)
            return (TopBarTab)bale_core_layout_top_bar_destination(null, -1, lib);
        fixed (char* ptr = page)
            return (TopBarTab)bale_core_layout_top_bar_destination(ptr, page.Length, lib);
    }

    internal static double TopBarIconInset(LayoutTokens tokens)
    {
        var native = tokens.Native;
        return bale_core_layout_top_bar_icon_inset(&native);
    }

    internal static double TopBarLabelLeft(LayoutTokens tokens)
    {
        var native = tokens.Native;
        return bale_core_layout_top_bar_label_left(&native);
    }

    internal static double TopBarWidth(LayoutTokens tokens, bool expanded, double labelWidth)
    {
        var native = tokens.Native;
        return bale_core_layout_top_bar_width(&native, Convert.ToByte(expanded), labelWidth);
    }

    internal static TopBarMark TopBarMark(LayoutTokens tokens, bool expanded, double labelWidth)
    {
        var native = tokens.Native;
        return bale_core_layout_top_bar_mark(&native, Convert.ToByte(expanded), labelWidth).ToManaged();
    }

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_layout_abi_version();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int bale_core_layout_tokens_compute(NativeLayoutPlatform platform, NativeLayoutTokensTable* output);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_layout_fill_positions(double firstLeft, double pitch, double* output, int count);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_layout_snap(double value, double step);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int bale_core_layout_dialog_button_width(
        double dialogInnerWidth, double gapMedium, double step, int buttonCount, double* output);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern byte bale_core_layout_accent_parse(char* chars, int length, uint* outArgb);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_layout_accent_from_server_color(char* chars, int length);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_layout_accent_text_from_server_color(char* chars, int length);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_layout_accent_backdrop_from_server_color(char* chars, int length);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_layout_edge_ramp_opacity(double opaque, double clear, double position);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_layout_edge_fade_opacity(NativeEdgeFadeMask* mask, double position);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeEdgeFadeMask bale_core_layout_edge_fade_for_row(NativeLayoutTokensTable* tokens, double left, double width);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeEdgeFadeMask bale_core_layout_edge_fade_for_grid(NativeLayoutTokensTable* tokens, double top, double height, byte alignedGrid);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeEdgeFadeMask bale_core_layout_edge_fade_for_grid_band(NativeLayoutTokensTable* tokens, double top, double height, NativeLayoutBand topFade);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeOverlayMenuLayout bale_core_layout_overlay_for_detail(
        NativeLayoutTokensTable* tokens, double openerBottom, double* rowHeights, int rowCount, byte hasHeader, double dividerHeight);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeOverlayMenuLayout bale_core_layout_overlay_for_calendar_filter(
        NativeLayoutTokensTable* tokens, double openerBottom, double* rowHeights, int rowCount, byte hasHeader);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeOverlayMenuLayout bale_core_layout_overlay_for_card(
        NativeLayoutTokensTable* tokens, double cardLeft, double cardTop, double cardWidth, double* rowHeights, int rowCount);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeOverlayMenuViewport bale_core_layout_overlay_viewport(
        byte isCapped, double rowsHeight, double step, double* rowHeights, int rowCount, int previousFirst, int focusedRow);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int bale_core_layout_az_column_rows(
        NativeLayoutTokensTable* tokens, int highlight, NativeAzColumnRow* outRows);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeTopBarTabState bale_core_layout_top_bar_tab_state_resolve(
        int tab, int current, int focused, byte barFocused);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int bale_core_layout_top_bar_destination(char* pageChars, int pageLen, int library);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_layout_top_bar_icon_inset(NativeLayoutTokensTable* tokens);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_layout_top_bar_label_left(NativeLayoutTokensTable* tokens);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern double bale_core_layout_top_bar_width(NativeLayoutTokensTable* tokens, byte expanded, double labelWidth);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeTopBarMark bale_core_layout_top_bar_mark(NativeLayoutTokensTable* tokens, byte expanded, double labelWidth);
}
