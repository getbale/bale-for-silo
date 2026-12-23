using System.Runtime.InteropServices;
using Bale.Core.Browse;

namespace Bale.Core.Native;

// The rail model's ABI (native/bale-core/src/abi_rail.rs): #[repr(C)] structs and numbers.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSlotLayout
{
    public double CanvasWidth;
    public double SafeInset;
    public int VisibleSlots;
    public double Gap;
    public double MinBreathing;
    public double CardWidth;
    public double CardHeight;
    public double Breathing;

    public static NativeSlotLayout From(RailSlotLayout layout) => new()
    {
        CanvasWidth = layout.CanvasWidth,
        SafeInset = layout.SafeInset,
        VisibleSlots = layout.VisibleSlots,
        Gap = layout.Gap,
        MinBreathing = layout.MinBreathing,
        CardWidth = layout.CardWidth,
        CardHeight = layout.CardHeight,
        Breathing = layout.Breathing,
    };
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSlotMetrics
{
    public double SafeWidth;
    public double FrameWidth;
    public double SideInset;
    public double TrailingInset;
    public double FrameStart;
    public double FrameEnd;
    public double Pitch;
    public int PosterPixelWidth;
    public int PosterPixelHeight;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeWindow
{
    public int Start;
    public int End;

    public readonly ArtworkWindow ToWindow() => new(Start, End);
    public static NativeWindow From(ArtworkWindow window) => new() { Start = window.Start, End = window.End };
}

internal static unsafe class BaleCoreRail
{
    private const string Library = "bale_core";

    // An explicit static constructor runs before the first extern call: the library's ABI version is checked first.
    static BaleCoreRail() => BaleCoreNative.EnsureLoaded();

    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_rail_season_window(int* counts, int count, int shown, int* bounds);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_rail_season_cards(int* counts, int count, int season, int* bounds);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_rail_season_at(int* counts, int count, int index);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_season_offset_delta(int oldIndex, int newIndex, double pitch);

    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_rail_layout_measure(int visibleSlots, double gap, double minBreathing, double heightOverWidth, double canvasWidth, double safeInset, NativeSlotLayout* output);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_layout_metrics(NativeSlotLayout* layout, NativeSlotMetrics* output);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_floor_to_half(double value);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_round_to_half(double value);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_layout_focused_start(NativeSlotLayout* layout, double focusScale, double ringOutset);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_layout_focused_end(NativeSlotLayout* layout, double focusScale, double ringOutset);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_layout_fits(NativeSlotLayout* layout, double focusScale, double ringOutset);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_layout_snap_offset(NativeSlotLayout* layout, int itemCount, double offset);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_layout_max_offset(NativeSlotLayout* layout, int itemCount);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_layout_extent_width(NativeSlotLayout* layout, int itemCount);
    [DllImport(Library, ExactSpelling = true)] public static extern double bale_core_rail_layout_scroll_offset(NativeSlotLayout* layout, int itemIndex, int itemCount, double currentOffset);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_layout_restore_offset(NativeSlotLayout* layout, double savedOffset, int itemIndex, int itemCount, double scrollableWidth, byte force, double* output);
    [DllImport(Library, ExactSpelling = true)] public static extern NativeWindow bale_core_rail_artwork_window(NativeSlotLayout* layout, int count, double offset, double viewportWidth);
}
