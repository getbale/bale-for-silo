using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.Foundation;

namespace Bale.Xbox.Services;

/// <summary>
/// The cards bale-core holds, for the pages in C#: bale-ui draws them.
/// </summary>
internal static class RustGridCards
{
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
}
