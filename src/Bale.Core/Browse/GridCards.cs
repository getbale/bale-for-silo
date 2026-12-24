using Bale.Core.Layout;
using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// The cards of a grid, held by Rust. They never change. Whoever got them disposes them. A card's index counts through all
/// rows, as bale_ui.dll numbers the cards of a library's Collections list.
/// </summary>
public sealed class GridCards : IDisposable
{
    private IReadOnlyList<PageRow>? _rows;

    internal GridCards(BaleCorePage page) => Page = page;

    /// <summary>What <see cref="Grid"/> gives of a grid without a card.</summary>
    public static ReadOnlySpan<byte> NoCards => """{"badge_style":null,"items":[]}"""u8;

    internal BaleCorePage Page { get; }

    /// <summary>One row, or none without a card; in a library's Collections list one per shelf, its title empty for the unnamed one.</summary>
    public IReadOnlyList<PageRow> Rows => _rows ??= Page.Rows();

    public int Count => Rows.Sum(row => row.Cards);

    /// <summary>The facts of one card, or null where there is none.</summary>
    public PageCard? Card(int index) => At(index) is { } at ? Page.Card(at.Row, at.Column) : null;

    /// <summary>What a card names on the server, or null where there is none.</summary>
    // Only a progress row identifies its cards by anything else.
    public string? ContentId(int index) => At(index) is { } at ? Page.Target(at.Row, at.Column)?.ItemId : null;

    /// <summary>The place of a title's card, or -1 when it has none.</summary>
    public int IndexOf(string contentId) => Page.Index(contentId) ?? -1;

    /// <summary>Where focus comes back to: the title's card, else the one now at the place it had; -1 without a card.</summary>
    public int ReturnIndex(string? contentId, int index)
    {
        if (Count == 0) return -1;
        var found = contentId is null ? -1 : IndexOf(contentId);
        return found >= 0 ? found : Math.Clamp(index, 0, Count - 1);
    }

    /// <summary>What Narrator calls the cards from this one on.</summary>
    public string[] Names(int from) => Page.Names(from);

    /// <summary>The address behind each of the cards' picture keys, null for a key they don't have.</summary>
    public Uri?[] Pictures(string[] keys) => Page.Pictures(keys);

    /// <summary>What bale_ui_grid_set_items reads of the cards from this one on, in Rust's own buffer: dispose it after handing it on.</summary>
    /// <param name="overlays">Null: no badges.</param>
    /// <param name="count">As many cards; null: all the others.</param>
    public BaleCoreBuffer Grid(int from, LayoutTokens tokens, CardOverlayPreferences? overlays, double rasterScale, int? count = null) =>
        Page.Grid(new(from, count, overlays?.Native, tokens.Poster.Width, rasterScale, Page.LanguageNames()));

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
