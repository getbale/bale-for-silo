using System.Globalization;
using Bale.Core.Text;

namespace Bale.Core.Browse;

public sealed record LibraryCollectionCell(LibraryCollection Collection, int Index, int GridIndex, int Row, int Column);
public sealed record LibraryCollectionRow(string? Header, IReadOnlyList<LibraryCollectionCell> Cells);

/// <summary>
/// screens/library/TvLibraryDetailScreen.kt CollectionsTab: non-empty named groups consume a full-span
/// header slot; unnamed buckets have no header. Track both lazy-grid slots and visual rows for focus.
/// </summary>
public sealed class LibraryCollectionsGrid
{
    public const int Columns = 6;
    public int ColumnCount { get; }
    public IReadOnlyList<LibraryCollectionRow> Rows { get; }
    public IReadOnlyList<LibraryCollectionCell> Cells { get; }
    public int[] FocusRowStarts { get; }

    /// <summary>Total collections across all groups, formatted for the page header ("84 collections").</summary>
    public string? CountText => CountLabel(Cells.Count);

    public static string? CountLabel(int count, CultureInfo? culture = null) =>
        count > 0 ? CountFormat.Noun(count, "collection", "collections", culture) : null;

    public LibraryCollectionsGrid(IReadOnlyList<LibraryCollectionSection> sections, int columns = Columns)
    {
        if (columns <= 0) throw new ArgumentOutOfRangeException(nameof(columns));
        ColumnCount = columns;
        var rows = new List<LibraryCollectionRow>();
        var cells = new List<LibraryCollectionCell>();
        List<LibraryCollectionCell>? row = null;
        var gridIndex = 0;
        foreach (var section in sections)
        {
            if (section.Collections.Count == 0) continue;
            if (section.Name.Length > 0)
            {
                rows.Add(new LibraryCollectionRow(section.Name, []));
                gridIndex++;
                row = null;
            }

            foreach (var collection in section.Collections)
            {
                if (row is null || row.Count == ColumnCount)
                {
                    row = [];
                    rows.Add(new LibraryCollectionRow(null, row));
                }
                var cell = new LibraryCollectionCell(collection, cells.Count, gridIndex++, rows.Count - 1, row.Count);
                row.Add(cell);
                cells.Add(cell);
            }
        }
        Rows = rows;
        Cells = cells;
        FocusRowStarts = rows.Where(row => row.Cells.Count > 0).Select(row => row.Cells[0].Index).ToArray();
    }

    // CollectionsTab's remembered ID is used only while it still exists; otherwise enter at the first card.
    public LibraryCollectionCell? Entry(string? rememberedId) =>
        Cells.FirstOrDefault(cell => cell.Collection.Id == rememberedId) ?? Cells.FirstOrDefault();

    /// <summary>theme/Layout.kt rememberTvGridBringIntoViewSpec: 12% leading / 22% trailing gutters, respecting the shell inset.</summary>
    public static double ScrollDistance(double offset, double size, double viewport, double topInset)
    {
        var start = Math.Max(viewport * 0.12, topInset);
        var end = viewport * 0.78;
        return offset < start ? offset - start : offset + size > end ? offset + size - end : 0;
    }

    /// <summary>
    /// ui-spec B.2 item 2: keep a focused row's art on one of the two grid resting lines (first or second art top)
    /// while holding the first row at offset 0 so any leading group heading stays visible.
    /// </summary>
    public static double AlignedScrollOffset(double artTop, double firstArtTop, double secondArtTop,
        double currentOffset, bool isFirstRow)
    {
        if (isFirstRow) return 0;
        var min = Math.Max(0, artTop - secondArtTop);
        var max = Math.Max(0, artTop - firstArtTop);
        return Math.Clamp(currentOffset, min, max);
    }

    public int Move(int index, GridDirection direction)
    {
        if (index < 0 || index >= Cells.Count) return index;
        var cell = Cells[index];
        if (direction is GridDirection.Left or GridDirection.Right)
        {
            var column = cell.Column + (direction == GridDirection.Left ? -1 : 1);
            return column >= 0 && column < Rows[cell.Row].Cells.Count ? Rows[cell.Row].Cells[column].Index : index;
        }

        // Focus skips the full-span headers, but never shifts sideways at a short row's missing cell.
        var step = direction == GridDirection.Up ? -1 : 1;
        for (var row = cell.Row + step; row >= 0 && row < Rows.Count; row += step)
        {
            if (Rows[row].Header is not null) continue;
            return cell.Column < Rows[row].Cells.Count ? Rows[row].Cells[cell.Column].Index : index;
        }
        return index;
    }
}
