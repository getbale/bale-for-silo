// The C# original, before the Rust port (docs/rust-port.md, "Rail model (phase 1)"), for differential tests only: what the
// Calendar's rail still uses of it.

namespace Bale.Core.Tests.Reference;

internal sealed record FocusMemoryItem(string ItemId, int IndexHint, int SlotHint);
internal readonly record struct FocusMemoryPosition(int Index, int Slot, double Offset);

/// <summary>Focus for one page entry. Holds only identities and hints, independent of its visual tree.</summary>
internal sealed class FocusMemory
{
    private readonly Dictionary<string, FocusMemoryItem> _zones = new(StringComparer.Ordinal);

    public string? FocusedZone { get; private set; }
    public IReadOnlyDictionary<string, FocusMemoryItem> Zones => _zones;
    public bool HasInput { get; private set; }

    public void NoteInput() => HasInput = true;

    /// <summary>Call after a viewer move or an explicit restore takes focus.</summary>
    public void Remember(IReadOnlyList<MediaRow> rows, int rowIndex, int itemIndex, int slot, RailSlotLayout layout)
    {
        var row = rows[rowIndex];
        FocusedZone = row.Id;
        _zones[row.Id] = new(row.Cards[itemIndex].ContentId, itemIndex, Math.Clamp(slot, 0, layout.VisibleSlots - 1));
    }

    public FocusMemoryPosition ResolveItem(MediaRow row, RailSlotLayout layout)
    {
        var items = row.Cards.Select(card => card.ContentId).ToArray();
        if (!_zones.TryGetValue(row.Id, out var memory) || items.Length == 0) return default;
        var index = Array.IndexOf(items, memory.ItemId);
        if (index < 0) index = Math.Clamp(memory.IndexHint, 0, items.Length - 1);

        var slot = Math.Min(memory.SlotHint, layout.VisibleSlots - 1);
        var first = Math.Clamp(index - slot, 0, Math.Max(0, items.Length - layout.VisibleSlots));
        return new(index, index - first, first * layout.Pitch);
    }
}
