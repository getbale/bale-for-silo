using System.Globalization;
using Bale.Core.Text;

namespace Bale.Core.Browse;

public sealed record LibraryCollectionCell(LibraryCollection Collection, int Slot, int SectionIndex, string? ShelfName);

/// <summary>Each non-empty section starts a fresh row. Only real cards have a focus index.</summary>
public sealed class LibraryCollectionsGrid
{
    public IReadOnlyList<LibraryCollectionCell> Cells { get; }
    public int[] FocusRowStarts { get; }

    /// <summary>Includes the blank slots between sections, with no padding after the last card.</summary>
    public int SlotCount => Cells.Count == 0 ? 0 : Cells[^1].Slot + 1;

    public string? CountText => CountLabel(Cells.Count);

    public static string? CountLabel(int count, CultureInfo? culture = null) =>
        count > 0 ? CountFormat.Noun(count, "collection", "collections", culture) : null;

    public LibraryCollectionsGrid(IReadOnlyList<LibraryCollectionSection> sections, int columns)
    {
        if (columns <= 0) throw new ArgumentOutOfRangeException(nameof(columns));
        var cells = new List<LibraryCollectionCell>();
        var rowStarts = new List<int>();
        var slot = 0;
        for (var sectionIndex = 0; sectionIndex < sections.Count; sectionIndex++)
        {
            var section = sections[sectionIndex];
            if (section.Collections.Count == 0) continue;
            slot += (columns - slot % columns) % columns;
            var name = section.Name.Length > 0 ? section.Name : null;
            foreach (var collection in section.Collections)
            {
                if (slot % columns == 0) rowStarts.Add(cells.Count);
                cells.Add(new LibraryCollectionCell(collection, slot++, sectionIndex, name));
            }
        }

        Cells = cells;
        FocusRowStarts = rowStarts.ToArray();
    }
}
