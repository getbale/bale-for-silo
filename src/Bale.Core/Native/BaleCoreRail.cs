using System.Runtime.InteropServices;
using System.Text.Json.Serialization;
using Bale.Core.Browse;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// The rail model's handle ABI (native/bale-core/src/abi_rail.rs): #[repr(C)] structs, numbers and UTF-16 ids.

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

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeUtf16
{
    public char* Chars;
    public int Length;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeUtf16List
{
    public char* Chars;
    public int* Lengths;
    public int Count;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeRows
{
    public NativeUtf16List Ids;
    public int* CardCounts;
    public byte* ExploreAll;
    public NativeUtf16List ContentIds;
    public NativeUtf16List Keys;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeReturnTarget
{
    public NativeUtf16 SectionId;
    public NativeUtf16 ItemId;
    public int SectionIndex;
    public int ItemIndex;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeReturnPosition
{
    public int SectionIndex;
    public int ItemIndex;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFocusPosition
{
    public int Index;
    public int Slot;
    public double Offset;
}

/// <summary>One remembered zone in the store's debug read-out (abi_rail.rs <c>ZoneJson</c>).</summary>
internal sealed record RailZoneJson(string Zone, string ItemId, int IndexHint, int SlotHint, string? ProgressKey);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow, RespectRequiredConstructorParameters = true)]
[JsonSerializable(typeof(RailZoneJson[]))]
internal sealed partial class BaleCoreRailJson : JsonSerializerContext;

internal sealed class FocusMemoryHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreRail.bale_core_rail_memory_destroy(handle); return true; }
}

/// <summary>
/// Pins UTF-16 id lists for one call: C#'s own strings go to Rust unchanged, so ids compare ordinally on both sides.
/// </summary>
internal sealed unsafe class PinnedIds : IDisposable
{
    private readonly List<GCHandle> _pins = [];

    public NativeUtf16List List(IReadOnlyCollection<string> values)
    {
        var chars = string.Concat(values).ToCharArray();
        var lengths = values.Select(value => value.Length).ToArray();
        return new() { Chars = (char*)Pin(chars), Lengths = (int*)Pin(lengths), Count = lengths.Length };
    }

    public NativeUtf16 Text(string value) => new() { Chars = (char*)Pin(value), Length = value.Length };

    /// <summary>Rows with their cards' content ids and <see cref="BrowseFocus.CardKey"/> keys.</summary>
    public NativeRows Rows(IReadOnlyList<MediaRow> rows)
    {
        var cards = rows.SelectMany(row => row.Cards.Select(card => (Row: row, Card: card))).ToArray();
        return new()
        {
            Ids = List(rows.Select(row => row.Id).ToArray()),
            CardCounts = (int*)Pin(rows.Select(row => row.Cards.Count).ToArray()),
            ExploreAll = (byte*)Pin(rows.Select(row => row.OffersExploreAll ? (byte)1 : (byte)0).ToArray()),
            ContentIds = List(cards.Select(entry => entry.Card.ContentId).ToArray()),
            Keys = List(cards.Select(entry => BrowseFocus.CardKey(entry.Row, entry.Card)).ToArray()),
        };
    }

    public void* Pin(object value)
    {
        var handle = GCHandle.Alloc(value, GCHandleType.Pinned);
        _pins.Add(handle);
        return (void*)handle.AddrOfPinnedObject();
    }

    public void Dispose()
    {
        foreach (var pin in _pins) pin.Free();
        _pins.Clear();
    }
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

    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_browse_resolve(NativeRows* rows, NativeReturnTarget* target, NativeReturnPosition* output);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_rail_item_count(NativeRows* rows);

    [DllImport(Library, ExactSpelling = true)] public static extern FocusMemoryHandle bale_core_rail_memory_create();
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_rail_memory_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_rail_memory_note_input(FocusMemoryHandle handle);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_memory_has_input(FocusMemoryHandle handle);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_rail_memory_remember(FocusMemoryHandle handle, NativeRows* rows, int rowIndex, int itemIndex, int slot, NativeSlotLayout* layout);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_memory_remember_card(FocusMemoryHandle handle, NativeUtf16 zone, NativeUtf16 item, int index, int slot, NativeSlotLayout* layout, byte focused);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_memory_resolve_cards(FocusMemoryHandle handle, NativeUtf16 zone, NativeUtf16List* items, NativeSlotLayout* layout, NativeFocusPosition* output);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_rail_memory_observe_rows(FocusMemoryHandle handle, NativeUtf16List* ids);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_rail_memory_resolve_zone(FocusMemoryHandle handle, NativeUtf16List* ids);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_memory_resolve_item(FocusMemoryHandle handle, NativeRows* rows, NativeSlotLayout* layout, NativeFocusPosition* output);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_memory_focused_zone(FocusMemoryHandle handle, byte** output, nuint* outputLength);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_rail_memory_zones(FocusMemoryHandle handle, byte** output, nuint* outputLength);


    /// <summary>Takes a buffer the library handed out, releasing it.</summary>
    public static byte[] Take(byte* buffer, nuint length)
    {
        try { return new ReadOnlySpan<byte>(buffer, checked((int)length)).ToArray(); }
        finally { BaleCoreNative.Free(buffer, length); }
    }
}
