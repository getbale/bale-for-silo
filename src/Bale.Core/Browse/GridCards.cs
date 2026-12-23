using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// The cards of a grid, held by Rust. They never change: an edit answers with new ones that share the untouched cards.
/// Whoever replaces them disposes the old ones.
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
    public PageCard? Card(int row, int column) => Page.Card(row, column);

    /// <summary>The cards with a title's flags set.</summary>
    public GridCards WithFlags(PageFlags flags) => new(Page.WithFlags(flags));

    /// <summary>The cards with a title's card as <paramref name="other"/> has it: the rollback of a failed edit.</summary>
    public GridCards WithCardsFrom(GridCards other, string contentId) => new(Page.WithCardsFrom(other.Page, contentId));

    /// <summary>These cards, then those of the <paramref name="next"/> page that they don't have yet, and how many those are.</summary>
    public (GridCards Cards, int Added) Append(GridCards next)
    {
        var cards = new GridCards(Page.WithAppended(next.Page));
        return (cards, cards.Count - Count);
    }

    public void Dispose() => Page.Dispose();
}
