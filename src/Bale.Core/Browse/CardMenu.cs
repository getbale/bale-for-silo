using System.Text.Json.Serialization;
using Bale.Core.Detail;

namespace Bale.Core.Browse;

/// <summary>What a row of a card's menu does. The names are those of native/bale-app (card_menu.rs).</summary>
[JsonConverter(typeof(JsonStringEnumConverter<CardAction>))]
public enum CardAction
{
    [JsonStringEnumMemberName("play")] Play,
    [JsonStringEnumMemberName("watched")] Watched,
    [JsonStringEnumMemberName("favorite")] Favorite,
    [JsonStringEnumMemberName("watchlist")] Watchlist,
    [JsonStringEnumMemberName("remove_from_home")] RemoveFromHome,
    [JsonStringEnumMemberName("details")] Details,
}

public sealed record CardMenuEntry(CardAction Action, string Label);

/// <summary>Optional callbacks and row order from TvMediaCardActions.kt, not Detail's More Actions dialog.</summary>
public static class CardMenu
{
    /// <summary>TvDetailEpisodeRail.kt exposes watched and favorite only, without Play or watchlist.</summary>
    public static IReadOnlyList<CardMenuEntry> ForEpisode(bool played, bool favorite) =>
        ForFlags(new ItemFlags(false, favorite, played), watchlist: false);

    public static IReadOnlyList<CardMenuEntry> ForFlags(ItemFlags flags, bool watchlist = true)
    {
        var entries = new List<CardMenuEntry>
        {
            new(CardAction.Watched, flags.Played ? "Mark as Unwatched" : "Mark as Watched"),
            new(CardAction.Favorite, flags.IsFavorite ? "Remove from Favorites" : "Add to Favorites"),
        };
        if (watchlist)
        {
            entries.Add(new(CardAction.Watchlist, flags.InWatchlist ? "Remove from Watchlist" : "Add to Watchlist"));
        }

        return entries;
    }

    public static ItemFlags Toggle(ItemFlags flags, CardAction action) => action switch
    {
        CardAction.Watched => flags with { Played = !flags.Played },
        CardAction.Favorite => flags with { IsFavorite = !flags.IsFavorite },
        CardAction.Watchlist => flags with { InWatchlist = !flags.InWatchlist },
        _ => throw new ArgumentOutOfRangeException(nameof(action), action, "Not a card toggle."),
    };

    /// <summary>Use Detail's existing writes; callers can optimistically apply Toggle and roll back on failure.</summary>
    public static async Task<ItemFlags> ToggleAsync(DetailFeed feed, string contentId, ItemFlags before, CardAction action,
        CancellationToken cancellationToken = default)
    {
        var after = Toggle(before, action);
        await (action switch
        {
            CardAction.Watched => feed.SetPlayedAsync(contentId, after.Played, cancellationToken),
            CardAction.Favorite => feed.SetFavoriteAsync(contentId, after.IsFavorite, cancellationToken),
            CardAction.Watchlist => feed.SetWatchlistAsync(contentId, after.InWatchlist, cancellationToken),
            _ => throw new ArgumentOutOfRangeException(nameof(action)),
        }).ConfigureAwait(false);
        return after;
    }
}
