using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// The rows of a landing page, held by Rust. They never change: an edit answers with new rows that share the untouched
/// cards. Whoever replaces them disposes the old ones.
/// </summary>
public sealed class LandingRows : IDisposable
{
    private IReadOnlyList<PageRow>? _rows;

    internal LandingRows(BaleCorePage page, bool incomplete, string? digest)
    {
        Page = page;
        Incomplete = incomplete;
        Digest = digest;
    }

    internal BaleCorePage Page { get; }

    /// <summary>What the rows were built from. Edited rows have none, so the next read always replaces them.</summary>
    internal string? Digest { get; }

    /// <summary>Some row could not be read to its end.</summary>
    public bool Incomplete { get; }

    public IReadOnlyList<PageRow> Rows => _rows ??= Page.Rows();

    /// <summary>The facts of one card, or null where there is none.</summary>
    public PageCard? Card(int row, int column) => Page.Card(row, column);

    /// <summary>The rows with a title's flags set on every card it has.</summary>
    public LandingRows WithFlags(PageFlags flags) => Edited(Page.WithFlags(flags));

    /// <summary>The rows with a title's cards as <paramref name="other"/> has them: the rollback of a failed edit.</summary>
    public LandingRows WithCardsFrom(LandingRows other, string contentId) => Edited(Page.WithCardsFrom(other.Page, contentId));

    /// <summary>The rows without the card at this place in the progress rows (<see cref="HomeCardDismissal"/>).</summary>
    public LandingRows WithoutDismissed(int row, int column) => Edited(Page.WithoutDismissed(row, column));

    public void Dispose() => Page.Dispose();

    private LandingRows Edited(BaleCorePage page) => new(page, Incomplete, digest: null);
}
