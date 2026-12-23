using Bale.Core.Native;

namespace Bale.Core.Requests;

/// <summary>
/// Where focus is on the Requests page. It outlives the rows it was made for: <see cref="RequestRows.Focus"/> finds the
/// same place in the rows of the next read.
/// </summary>
/// <param name="Row">The key of the row focus was last on; null until the viewer moves.</param>
/// <param name="Cards">By the row's key: the card focus was last on.</param>
/// <param name="At">The place of all that in the rows that were asked.</param>
public sealed record RequestsFocus(string? Row, IReadOnlyDictionary<string, RequestRowFocus> Cards, PagePosition At)
{
    /// <summary>The first card, before the viewer moved.</summary>
    public static RequestsFocus First { get; } = new(null, new Dictionary<string, RequestRowFocus>(), default);

    /// <summary>The viewer moved to a card.</summary>
    /// <param name="slot">Its place among the cards in view.</param>
    public RequestsFocus MovedTo(string row, string card, PagePosition at, int slot) =>
        new(row, new Dictionary<string, RequestRowFocus>(Cards) { [row] = new(card, at.Column, slot) }, at);

    /// <summary>Back to every row's first card. Where a row's card stands in view stays.</summary>
    public RequestsFocus Restarted() =>
        new(null, Cards.ToDictionary(row => row.Key, row => new RequestRowFocus(null, 0, row.Value.Slot)), default);
}

/// <param name="Key">The card's; null for the first one.</param>
/// <param name="Column">Its place in the row, which the next card takes over when it is gone.</param>
/// <param name="Slot">Its place among the cards in view.</param>
public sealed record RequestRowFocus(string? Key, int Column, int Slot);
