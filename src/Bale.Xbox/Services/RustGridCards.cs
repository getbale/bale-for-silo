using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.Foundation;

namespace Bale.Xbox.Services;

/// <summary>
/// What the pages with a grid of cards share (<see cref="RustGridPage"/>, <see cref="RustSearchPage"/>,
/// <see cref="RustPersonPage"/>): bale_core.dll holds the cards, bale_ui.dll draws them.
/// </summary>
internal static class RustGridCards
{
    /// <summary>Draws the cards from this one on: in place of those on screen, or after them when it isn't the first.</summary>
    /// <param name="cards">Null: none.</param>
    /// <param name="badges">Null: none.</param>
    internal static void Draw(RustUi rust, RustGridHost host, GridCards? cards, int from, CardOverlayPreferences? badges,
        int focus = -1, int line = 0)
    {
        if (cards is null)
        {
            rust.SetItems(GridCards.NoCards, append: false);
            host.SetItems(Array.Empty<string>(), append: false);
            return;
        }
        using (var grid = cards.Grid(from, LayoutV2.Tokens, badges, Scale(host)))
            rust.SetItems(grid.Span, from > 0, focus, line);
        host.SetItems(cards.Names(from), from > 0);
    }

    /// <summary>Draws a title's card anew in its place, after its menu changed it or the server refused the change.</summary>
    /// <param name="badges">Null: none.</param>
    internal static void DrawAgain(RustUi rust, RustGridHost host, GridCards? cards, string contentId, CardOverlayPreferences? badges)
    {
        if (cards?.IndexOf(contentId) is not (>= 0 and var index)) return;
        using var grid = cards.Grid(index, LayoutV2.Tokens, badges, Scale(host), count: 1);
        rust.SetCard(index, grid.Span);
    }

    private static double Scale(RustGridHost host) => host.XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;

    /// <summary>The pictures bale_ui.dll asks for by their keys; the address is null for a key the page doesn't have.</summary>
    /// <param name="wanted">Its JSON list of keys.</param>
    /// <param name="others">The page's pictures that are on no card.</param>
    internal static (string Key, Uri? Address)[] Pictures(string wanted, GridCards? cards, IReadOnlyDictionary<string, Uri>? others = null)
    {
        var keys = PictureKeys(wanted);
        var addresses = cards?.Pictures(keys) ?? new Uri?[keys.Length];
        return keys.Select((key, i) => (key, addresses[i] ?? others?.GetValueOrDefault(key))).ToArray();
    }

    internal static string[] PictureKeys(string wanted)
    {
        using var parsed = JsonDocument.Parse(wanted);
        return parsed.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty).ToArray();
    }

    /// <summary>A card for its menu; null where there is none, and for a collection's, which has no menu.</summary>
    /// <param name="set">Shows the menu's change before the server has answered.</param>
    /// <param name="restore">Takes it back for the title of this content id: the server refused it.</param>
    internal static RustCardTarget? MenuTarget(PageCard? shown, Action<PageFlags> set, Action<string> restore, Rect? anchor)
    {
        if (shown is not { Collection: null } card) return null;
        var flags = new ItemFlags(card.InWatchlist, card.Favorite, card.Played);
        return new RustCardTarget(card.ContentId, flags, CardMenu.ForFlags(flags),
            (updated, action) => set(new PageFlags(card.ContentId, updated.InWatchlist, updated.IsFavorite, updated.Played,
                ClearProgress: action == CardAction.Watched)),
            () => restore(card.ContentId), anchor);
    }

    /// <summary>The same for the card in this place of a grid.</summary>
    internal static RustCardTarget? MenuTarget(GridCards? cards, int index, Action<PageFlags> set, Action<string> restore, Rect? anchor) =>
        MenuTarget(cards?.Card(index), set, restore, anchor);

    /// <summary>
    /// The title this card opens; null where there is no card, and for a collection's, which opens a grid.
    /// </summary>
    internal static string? Opens(GridCards? cards, int index) => cards?.Card(index) is { Collection: null } card ? card.ContentId : null;
}
