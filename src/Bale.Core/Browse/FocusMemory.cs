using System.Text;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Browse;

public sealed record FocusMemoryItem(string ItemId, int IndexHint, int SlotHint);
public readonly record struct FocusMemoryPosition(int Index, int Slot, double Offset);

/// <summary>
/// Focus for one page entry (Calendar). Holds only identities and hints, independent of its visual tree. The store lives
/// in Rust (native/bale-core/src/rail/focus.rs, behavior-spec RT-1); ids cross as UTF-16, so they compare ordinally.
/// </summary>
public sealed class FocusMemory
{
    private readonly FocusMemoryHandle _handle;

    public FocusMemory()
    {
        BaleCoreNative.EnsureLoaded();
        _handle = BaleCoreRail.bale_core_rail_memory_create();
    }

    public unsafe string? FocusedZone
    {
        get
        {
            byte* buffer;
            nuint length;
            return BaleCoreRail.bale_core_rail_memory_focused_zone(_handle, &buffer, &length) != 0
                ? Encoding.Unicode.GetString(BaleCoreRail.Take(buffer, length))
                : null;
        }
    }

    /// <summary>The remembered zones, for the debug read-out (§6.7 rule 7) and tests.</summary>
    public unsafe IReadOnlyDictionary<string, FocusMemoryItem> Zones
    {
        get
        {
            byte* buffer;
            nuint length;
            if (BaleCoreRail.bale_core_rail_memory_zones(_handle, &buffer, &length) == 0) return new Dictionary<string, FocusMemoryItem>();
            var zones = JsonSerializer.Deserialize(BaleCoreRail.Take(buffer, length), BaleCoreRailJson.Default.RailZoneJsonArray) ?? [];
            return zones.ToDictionary(zone => zone.Zone, zone => new FocusMemoryItem(zone.ItemId, zone.IndexHint, zone.SlotHint),
                StringComparer.Ordinal);
        }
    }

    public bool HasInput => BaleCoreRail.bale_core_rail_memory_has_input(_handle) != 0;

    public void NoteInput() => BaleCoreRail.bale_core_rail_memory_note_input(_handle);

    /// <summary>RT-3: capture the identity and slot of a card in an already ordered rail.</summary>
    public unsafe void RememberRail(string zone, string item, int index, int slot, RailSlotLayout layout, bool focused)
    {
        using var pins = new PinnedIds();
        var nativeLayout = NativeSlotLayout.From(layout);
        if (BaleCoreRail.bale_core_rail_memory_remember_card(_handle, pins.Text(zone), pins.Text(item), index, slot,
            &nativeLayout, focused ? (byte)1 : (byte)0) == 0)
            throw new BaleCoreException("focus memory remember rail failed");
    }

    /// <summary>RT-3: resolve a rail's item by identity and put it in its remembered slot where possible.</summary>
    public unsafe FocusMemoryPosition? ResolveRail(string zone, IReadOnlyList<string> items, RailSlotLayout layout)
    {
        using var pins = new PinnedIds();
        var ids = pins.List(items.Select((item, index) => item.Length == 0 ? $"\0slot:{index}" : item).ToArray());
        var nativeLayout = NativeSlotLayout.From(layout);
        NativeFocusPosition position;
        return BaleCoreRail.bale_core_rail_memory_resolve_cards(_handle, pins.Text(zone), &ids, &nativeLayout, &position) != 0
            ? new(position.Index, position.Slot, position.Offset) : null;
    }
}
