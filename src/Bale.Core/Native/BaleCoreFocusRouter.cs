using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Bale.Core.Browse;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// The focus-router handle ABI (native/bale-core/src/abi_focus_router.rs):
// FocusMap is compiled once into an immutable Rust handle (cached per FocusMap via ConditionalWeakTable);
// each key press passes small fixed-size arguments and receives a fixed-layout FocusRouteResult.

internal sealed class FocusMapHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreFocusRouter.bale_core_focus_map_destroy(handle); return true; }
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSpanArg
{
    public int Offset;
    public int Len;

    public static NativeSpanArg Null => new() { Offset = 0, Len = -1 };
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFocusEdgeArg
{
    public byte Kind;
    public byte HasItem;
    public byte Pad0;
    public byte Pad1;
    public int Item;
    public NativeSpanArg ZoneId;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFocusZoneArg
{
    public NativeSpanArg Id;
    public int Count;
    public int Columns;
    public byte EntryRule;
    public byte Layout;
    public byte UseGridPageEdges;
    public byte HasRemembered;
    public byte HasSelected;
    public byte HasNamedItem;
    public byte Pad0;
    public byte Pad1;
    public int Remembered;
    public int Selected;
    public int NamedItem;
    public NativeSpanArg GridRowStarts;
    public NativeFocusEdgeArg Left;
    public NativeFocusEdgeArg Right;
    public NativeFocusEdgeArg Up;
    public NativeFocusEdgeArg Down;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFocusMapArg
{
    public byte Back;
    public byte HasOverlay;
    public byte OverlayCapturesDirections;
    public byte HasOverlayReturnTo;
    public byte HasRememberedContent;
    public byte HasMenuAnchorItem;
    public byte Pad0;
    public byte Pad1;
    public int OverlayReturnToItem;
    public int RememberedContentItem;
    public int MenuAnchorItem;
    public NativeSpanArg OverlayReturnToZone;
    public NativeSpanArg DefaultContentZone;
    public NativeSpanArg RememberedContentZone;
    public NativeSpanArg BackZone;
    public NativeFocusZoneArg OverlayZone;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFocusRouteResult
{
    public byte Kind;
    public byte HasTarget;
    public byte HasEdgeName;
    public byte EdgeDirection;
    public int TargetZoneIndex;
    public int TargetItem;
}

internal static unsafe class BaleCoreFocusRouter
{
    private const string Library = "bale_native";

    private static readonly ConditionalWeakTable<FocusMap, FocusMapHandle> Handles = new();

    [DllImport(Library, ExactSpelling = true)]
    public static extern FocusMapHandle bale_core_focus_map_create(
        in NativeFocusMapArg map,
        NativeFocusZoneArg* zones,
        nuint zonesLen,
        char* chars,
        nuint charsLen,
        int* rowStarts,
        nuint rowStartsLen);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_focus_map_destroy(nint handle);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_focus_map_route(
        FocusMapHandle handle,
        byte hasCurrent,
        char* currentZoneChars,
        int currentZoneLen,
        int currentItem,
        byte input,
        out NativeFocusRouteResult output);

    public static FocusRoute Route(FocusMap map, FocusAddress? current, FocusInput input)
    {
        var handle = Handles.GetValue(map, CreateHandle);
        NativeFocusRouteResult result;
        if (current is { } address)
        {
            fixed (char* zoneChars = address.ZoneId)
            {
                bale_core_focus_map_route(
                    handle,
                    1,
                    zoneChars,
                    address.ZoneId?.Length ?? 0,
                    address.Item,
                    (byte)input,
                    out result);
            }
        }
        else
        {
            bale_core_focus_map_route(handle, 0, null, 0, 0, (byte)input, out result);
        }

        var kind = (FocusRouteKind)result.Kind;
        FocusAddress? target = null;
        if (result.HasTarget != 0)
        {
            var zoneId = result.TargetZoneIndex == -1
                ? map.Overlay!.Zone.Id
                : map.Zones[result.TargetZoneIndex].Id;
            target = new FocusAddress(zoneId, result.TargetItem);
        }

        string? edgeName = null;
        if (result.HasEdgeName != 0)
        {
            var overlayZone = map.Overlay!.Zone;
            edgeName = result.EdgeDirection switch
            {
                0 => overlayZone.Left.ZoneId,
                1 => overlayZone.Right.ZoneId,
                2 => overlayZone.Up.ZoneId,
                _ => overlayZone.Down.ZoneId,
            };
        }

        return new FocusRoute(kind, target, edgeName);
    }

    private static FocusMapHandle CreateHandle(FocusMap map)
    {
        var chars = new List<char>(128);
        var rowStarts = new List<int>(16);

        NativeSpanArg AddString(string? value)
        {
            if (value is null) return NativeSpanArg.Null;
            var offset = chars.Count;
            chars.AddRange(value);
            return new NativeSpanArg { Offset = offset, Len = value.Length };
        }

        NativeSpanArg AddRowStarts(int[]? starts)
        {
            if (starts is not { Length: > 0 }) return NativeSpanArg.Null;
            var offset = rowStarts.Count;
            rowStarts.AddRange(starts);
            return new NativeSpanArg { Offset = offset, Len = starts.Length };
        }

        NativeFocusEdgeArg PackEdge(FocusEdge edge) => new()
        {
            Kind = (byte)edge.Kind,
            HasItem = (byte)(edge.Item.HasValue ? 1 : 0),
            Item = edge.Item ?? 0,
            ZoneId = AddString(edge.ZoneId),
        };

        NativeFocusZoneArg PackZone(FocusZone zone) => new()
        {
            Id = AddString(zone.Id),
            Count = zone.Count,
            Columns = zone.Columns,
            EntryRule = (byte)zone.EntryRule,
            Layout = (byte)zone.Layout,
            UseGridPageEdges = (byte)(zone.UseGridPageEdges ? 1 : 0),
            HasRemembered = (byte)(zone.Remembered.HasValue ? 1 : 0),
            HasSelected = (byte)(zone.Selected.HasValue ? 1 : 0),
            HasNamedItem = (byte)(zone.NamedItem.HasValue ? 1 : 0),
            Remembered = zone.Remembered ?? 0,
            Selected = zone.Selected ?? 0,
            NamedItem = zone.NamedItem ?? 0,
            GridRowStarts = AddRowStarts(zone.GridRowStarts),
            Left = PackEdge(zone.Left),
            Right = PackEdge(zone.Right),
            Up = PackEdge(zone.Up),
            Down = PackEdge(zone.Down),
        };

        var zoneCount = map.Zones.Count;
        var zones = new NativeFocusZoneArg[zoneCount];
        for (var i = 0; i < zoneCount; i++)
            zones[i] = PackZone(map.Zones[i]);

        var mapArg = new NativeFocusMapArg
        {
            Back = (byte)map.Back,
            HasOverlay = (byte)(map.Overlay is not null ? 1 : 0),
            OverlayCapturesDirections = (byte)(map.Overlay?.CapturesDirections == true ? 1 : 0),
            HasOverlayReturnTo = (byte)(map.Overlay?.ReturnTo.HasValue == true ? 1 : 0),
            HasRememberedContent = (byte)(map.RememberedContent.HasValue ? 1 : 0),
            HasMenuAnchorItem = (byte)(map.MenuAnchorItem.HasValue ? 1 : 0),
            OverlayReturnToItem = map.Overlay?.ReturnTo?.Item ?? 0,
            RememberedContentItem = map.RememberedContent?.Item ?? 0,
            MenuAnchorItem = map.MenuAnchorItem ?? 0,
            OverlayReturnToZone = AddString(map.Overlay?.ReturnTo?.ZoneId),
            DefaultContentZone = AddString(map.DefaultContentZone),
            RememberedContentZone = AddString(map.RememberedContent?.ZoneId),
            BackZone = AddString(map.BackZone),
            OverlayZone = map.Overlay is { } overlay ? PackZone(overlay.Zone) : default,
        };

        var charSpan = CollectionsMarshal.AsSpan(chars);
        var rowSpan = CollectionsMarshal.AsSpan(rowStarts);

        fixed (NativeFocusZoneArg* zonesPtr = zones)
        fixed (char* charsPtr = charSpan)
        fixed (int* rowStartsPtr = rowSpan)
        {
            return bale_core_focus_map_create(
                in mapArg,
                zonesPtr,
                (nuint)zones.Length,
                charsPtr,
                (nuint)charSpan.Length,
                rowStartsPtr,
                (nuint)rowSpan.Length);
        }
    }
}
