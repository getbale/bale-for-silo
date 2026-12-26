// The C# original, before the Rust port (docs/rust-port.md, "Next candidates" slice 2), for differential tests only.
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal static class ReferenceFocusRouter
{
    public static FocusRoute Route(FocusMap map, FocusAddress? current, FocusInput input)
    {
        if (input == FocusInput.Back) return Back(map, current);
        if (map.Overlay is { CapturesDirections: true, Zone: var overlay })
        {
            if (input is FocusInput.Open or FocusInput.Restore || current is not { } address || address.ZoneId != overlay.Id)
                return IsFocusInput(input) ? Enter(overlay) : default;
            var move = InZone(overlay, address.Item, input);
            return move.Kind == FocusRouteKind.Stop && EdgeOf(overlay, input) is { Kind: FocusEdgeKind.Named } overlayEdge
                ? new(FocusRouteKind.NamedEdge, EdgeName: overlayEdge.ZoneId)
                : move;
        }

        var zoneIndex = IndexOf(map.Zones, current?.ZoneId);
        if (input is FocusInput.Open or FocusInput.Restore) return EnterContent(map);
        if (zoneIndex < 0) return input == FocusInput.ItemRemoved ? EnterContent(map) : default;

        var zone = map.Zones[zoneIndex];
        var item = current!.Value.Item;
        if (input == FocusInput.ItemRemoved)
        {
            if (zone.Count > 0) return FocusRoute.Move(zone.Id, Math.Clamp(item, 0, zone.Count - 1));
            var next = Neighbor(map, zoneIndex, 1);
            return next.Kind != FocusRouteKind.Stop ? next : Neighbor(map, zoneIndex, -1);
        }

        if (!Contains(zone, item)) return default;

        if (zone.Id == FocusMap.TopBar && input == FocusInput.Down)
            return map.MenuAnchorItem == item ? new(FocusRouteKind.EnterMenu) : EnterContent(map, includeBar: false);

        var inside = InZone(zone, item, input);
        if (inside.Kind != FocusRouteKind.Stop) return inside;
        var edge = EdgeOf(zone, input, item);
        return edge.Kind switch
        {
            FocusEdgeKind.NextZone when input is FocusInput.Up or FocusInput.Down =>
                Neighbor(map, zoneIndex, input == FocusInput.Up ? -1 : 1),
            FocusEdgeKind.Named when IndexOf(map.Zones, edge.ZoneId) is var named && named >= 0 => Enter(map.Zones[named], edge.Item),
            _ => default,
        };
    }

    private static FocusEdge EdgeOf(FocusZone zone, FocusInput input, int item = 0) => input switch
    {
        FocusInput.Left => zone.Left,
        FocusInput.Right => zone.Right,
        FocusInput.Up when !zone.UseGridPageEdges || GridRow(zone, item).Start == 0 => zone.Up,
        FocusInput.Down when zone.Layout != FocusZoneLayout.Grid => zone.Down,
        // Only the last row can hand off to Retry. A gap before an intermediate grouped row is a stop.
        FocusInput.Down when zone.UseGridPageEdges && GridRow(zone, item).End == zone.Count => zone.Down,
        _ => default,
    };

    private static bool IsFocusInput(FocusInput input) => input is FocusInput.Left or FocusInput.Right or FocusInput.Up
        or FocusInput.Down or FocusInput.Open or FocusInput.Restore or FocusInput.ItemRemoved;

    private static FocusRoute InZone(FocusZone zone, int item, FocusInput input)
    {
        if (input == FocusInput.ItemRemoved)
            return zone.Count > 0 ? FocusRoute.Move(zone.Id, Math.Clamp(item, 0, zone.Count - 1)) : default;
        if (item < 0 || item >= zone.Count) return default;
        var target = zone.Layout switch
        {
            FocusZoneLayout.Grid when zone.UseGridPageEdges => GridPageTarget(zone, item, input),
            FocusZoneLayout.Grid when input is FocusInput.Left or FocusInput.Right or FocusInput.Up or FocusInput.Down =>
                CatalogGridNavigationReference.Move(item, zone.Count, zone.Columns, GridDirectionOf(input)),
            FocusZoneLayout.Horizontal when input == FocusInput.Left => item - 1,
            FocusZoneLayout.Horizontal when input == FocusInput.Right => item + 1,
            FocusZoneLayout.Vertical when input == FocusInput.Up => item - 1,
            FocusZoneLayout.Vertical when input == FocusInput.Down => item + 1,
            _ => item,
        };
        return target != item && target >= 0 && target < zone.Count ? FocusRoute.Move(zone.Id, target) : default;
    }

    private static int GridPageTarget(FocusZone zone, int item, FocusInput input)
    {
        var (start, end) = GridRow(zone, item);
        switch (input)
        {
            case FocusInput.Left when item > start:
                return item - 1;
            case FocusInput.Right when item + 1 < end:
                return item + 1;
            case FocusInput.Up when start > 0:
            {
                var previous = GridRow(zone, start - 1);
                var target = previous.Start + item - start;
                return target < previous.End ? target : item;
            }
            case FocusInput.Down when end < zone.Count:
            {
                var next = GridRow(zone, end);
                var target = end + item - start;
                if (target < next.End) return target;
                return next.End == zone.Count || zone.GridRowStarts is { Length: > 0 } ? next.End - 1 : item;
            }
            default:
                return item;
        }
    }

    private static (int Start, int End) GridRow(FocusZone zone, int item)
    {
        if (zone.GridRowStarts is { Length: > 0 } starts)
        {
            var row = Array.BinarySearch(starts, item);
            if (row < 0) row = ~row - 1;
            return (starts[row], row + 1 < starts.Length ? starts[row + 1] : zone.Count);
        }
        var columns = Math.Max(1, zone.Columns);
        var start = item / columns * columns;
        return (start, start + Math.Min(columns, zone.Count - start));
    }

    private static GridDirection GridDirectionOf(FocusInput input) => input switch
    {
        FocusInput.Left => GridDirection.Left,
        FocusInput.Right => GridDirection.Right,
        FocusInput.Up => GridDirection.Up,
        _ => GridDirection.Down,
    };

    private static FocusRoute Back(FocusMap map, FocusAddress? current)
    {
        if (map.Overlay is { } overlay)
        {
            var target = overlay.ReturnTo;
            var index = IndexOf(map.Zones, target?.ZoneId);
            return new(FocusRouteKind.CloseOverlay,
                index >= 0 && Contains(map.Zones[index], target?.Item) ? target : null);
        }
        if (current?.ZoneId == FocusMap.TopBar && EnterContent(map, includeBar: false) is { Kind: FocusRouteKind.Move } content)
            return content;
        if (map.BackZone is { } backZone && current is { } address && address.ZoneId != backZone
            && IndexOf(map.Zones, backZone) is var back && back >= 0 && map.Zones[back].Count > 0)
            return Enter(map.Zones[back]);
        return new(map.Back switch
        {
            FocusBackDestination.Pop => FocusRouteKind.Pop,
            FocusBackDestination.Home => FocusRouteKind.Home,
            _ => FocusRouteKind.Exit,
        });
    }

    private static FocusRoute EnterContent(FocusMap map, bool includeBar = true)
    {
        var remembered = IndexOf(map.Zones, map.RememberedContent?.ZoneId);
        if (remembered >= 0 && map.RememberedContent is { } address && map.Zones[remembered] is { Count: > 0 } zone)
            return address.Item >= 0 && address.Item < zone.Count ? new(FocusRouteKind.Move, address) : Enter(zone);

        var preferred = IndexOf(map.Zones, map.DefaultContentZone);
        if (preferred >= 0 && map.Zones[preferred] is { Count: > 0 } entry) return Enter(entry);

        var first = map.Zones.FirstOrDefault(zone => zone.Count > 0 && zone.Id != FocusMap.TopBar);
        return first is not null ? Enter(first)
            : includeBar && map.Zones.FirstOrDefault(zone => zone.Id == FocusMap.TopBar) is { } bar ? Enter(bar) : default;
    }

    private static FocusRoute Enter(FocusZone zone, int? item = null)
    {
        if (zone.Count <= 0) return default;
        if (Contains(zone, item)) return FocusRoute.Move(zone.Id, item!.Value);
        var preferred = zone.EntryRule switch
        {
            FocusEntryRule.Remembered => zone.Remembered,
            FocusEntryRule.Selected => zone.Selected,
            FocusEntryRule.Named => zone.NamedItem,
            _ => null,
        };
        if (zone.EntryRule == FocusEntryRule.Remembered && !Contains(zone, preferred)) preferred = zone.NamedItem;
        return FocusRoute.Move(zone.Id, Contains(zone, preferred) ? preferred!.Value : 0);
    }

    private static bool Contains(FocusZone zone, int? index) => index >= 0 && index < zone.Count;

    private static FocusRoute Neighbor(FocusMap map, int zoneIndex, int step)
    {
        for (var next = zoneIndex + step; next >= 0 && next < map.Zones.Count; next += step)
            if (map.Zones[next].Count > 0) return Enter(map.Zones[next]);
        return default;
    }

    private static int IndexOf(IReadOnlyList<FocusZone> zones, string? id)
    {
        for (var index = 0; index < zones.Count; index++)
            if (zones[index].Id == id) return index;
        return -1;
    }
}

internal static class CatalogGridNavigationReference
{
    public static int Move(int index, int count, int columns, GridDirection direction)
    {
        if (columns <= 0 || index < 0 || index >= count) return index;
        var target = direction switch
        {
            GridDirection.Left when index % columns > 0 => index - 1,
            GridDirection.Right when index % columns < columns - 1 => index + 1,
            GridDirection.Up => index - columns,
            GridDirection.Down => index + columns,
            _ => index,
        };
        return target >= 0 && target < count ? target : index;
    }
}
