namespace Bale.Core.Detail;

/// <summary>
/// What a title page takes from the server after a Watched write, read together and put in place at once: the title, the
/// episode Play plays, a series' seasons and the episodes of the seasons on the page.
/// </summary>
public sealed record DetailWatchedState(ItemDetail Title, ItemDetail? Playing, IReadOnlyList<SeasonChoice> Seasons,
    IReadOnlyDictionary<long, IReadOnlyList<EpisodeCard>> Episodes)
{
    /// <summary>What the page says when this read fails: the write itself stands.</summary>
    public static string FailedMessage(ItemDetail title) => title.PlaysEpisodes
        ? "Updated, but couldn't refresh episodes. Try again."
        : "Updated, but couldn't refresh this title. Try again.";

    /// <param name="playing">The episode Play plays: the player starts at the position in its own detail.</param>
    /// <param name="loaded">The numbers of the seasons whose episodes are on the page.</param>
    public static async Task<DetailWatchedState> ReadAsync(DetailFeed feed, ItemDetail title, string? playing,
        IEnumerable<long> loaded, CancellationToken cancellationToken = default)
    {
        var detail = feed.GetAsync(title.ContentId);
        var episode = playing is null ? null : feed.GetAsync(playing);
        var seasons = title.IsSeries ? feed.SeasonsAsync(title.ContentId, cancellationToken)
            : Task.FromResult<IReadOnlyList<SeasonChoice>>(Array.Empty<SeasonChoice>());
        var episodes = loaded.ToDictionary(number => number, number => feed.EpisodesAsync(title.ContentId, number, cancellationToken));
        var reads = new List<Task> { detail, seasons };
        if (episode is not null) reads.Add(episode);
        reads.AddRange(episodes.Values);
        await Task.WhenAll(reads).WaitAsync(cancellationToken).ConfigureAwait(false);
        return new(detail.Result, episode?.Result, seasons.Result, episodes.ToDictionary(read => read.Key, read => read.Value.Result));
    }

    /// <summary>
    /// <paramref name="shown"/> with the new counts, each season in its place: the page keeps its episodes by a season's
    /// position.
    /// </summary>
    public IReadOnlyList<SeasonChoice> SeasonsFor(IReadOnlyList<SeasonChoice> shown) =>
        shown.Select(season => Seasons.FirstOrDefault(read => read.Number == season.Number) ?? season).ToList();
}
