using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// The cards of a grid, held by Rust. They never change. Whoever got them disposes them. A card's index counts through all
/// rows, as bale-ui numbers the cards of a library's Collections list.
/// </summary>
public sealed class GridCards : IDisposable
{
    private IReadOnlyList<PageRow>? _rows;

    internal GridCards(BaleCorePage page) => Page = page;

    internal BaleCorePage Page { get; }

    /// <summary>One row, or none without a card; in a library's Collections list one per shelf, its title empty for the unnamed one.</summary>
    public IReadOnlyList<PageRow> Rows => _rows ??= Page.Rows();

    public int Count => Rows.Sum(row => row.Cards);

    /// <summary>The facts of one card, or null where there is none.</summary>
    public PageCard? Card(int index) => At(index) is { } at ? Page.Card(at.Row, at.Column) : null;

    /// <summary>What a card names on the server, or null where there is none.</summary>
    // Only a progress row identifies its cards by anything else.
    public string? ContentId(int index) => At(index) is { } at ? Page.Target(at.Row, at.Column)?.ItemId : null;

    public void Dispose() => Page.Dispose();

    private PagePosition? At(int index)
    {
        if (index < 0) return null;
        for (var row = 0; row < Rows.Count; row++)
        {
            if (index < Rows[row].Cards) return new(row, index);
            index -= Rows[row].Cards;
        }
        return null;
    }
}
