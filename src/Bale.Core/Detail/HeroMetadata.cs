using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Detail;

/// <summary>
/// The compact hero's metadata line (TVDetailHero.factsRow): the outlined content rating, then the
/// <paramref name="Leading"/> facts (year, runtime or season count, or air date), the external
/// <paramref name="Ratings"/> in the server's order and the <paramref name="Trailing"/> type and genres, dot-separated.
/// The metadata line shows the first two ratings as boxes (<see cref="RatingBoxes"/>).
/// </summary>
public sealed record HeroMetadata(
    string? ContentRating, IReadOnlyList<string> Leading, IReadOnlyList<DisplayRating> Ratings, IReadOnlyList<string> Trailing)
{
    /// <summary>The line after the rating badge, as read.</summary>
    public string Text
    {
        get
        {
            var parts = new List<string>(Leading);
            parts.AddRange(Ratings.Select(rating => $"{rating.Name} {rating.Display}"));
            parts.AddRange(Trailing);
            return string.Join(" · ", parts);
        }
    }

    public bool Equals(HeroMetadata? other) => other is not null && ContentRating == other.ContentRating
        && Ratings.SequenceEqual(other.Ratings) && Leading.SequenceEqual(other.Leading) && Trailing.SequenceEqual(other.Trailing);

    public override int GetHashCode() => HashCode.Combine(ContentRating, Text);

    public override string ToString() => ContentRating is null ? Text : $"[{ContentRating}] {Text}";

    internal static HeroMetadata FromCard(CatalogItem item) =>
        Format(item.ContentRating,
            Facts(item.Type, item.Year, BrowseFeed.LengthMinutes(item.Runtime, item.DurationSeconds),
                airDate: item.Type == "episode" ? item.ReleaseDate : null),
            CardRatings(item), SourceTokens(item.Type, item.Genres));

    /// <summary>
    /// List rows carry no server-chosen ratings list, only the raw IMDb and TMDB scores, so a card shows the list an
    /// older server implies: IMDb then TMDB, never Rotten Tomatoes (DisplayRating.swift fallback).
    /// </summary>
    internal static IReadOnlyList<DisplayRating> CardRatings(CatalogItem item) =>
        new[] { DetailFeed.OutOfTen("imdb", "IMDb", item.RatingImdb), DetailFeed.OutOfTen("tmdb", "TMDB", item.RatingTmdb) }
            .OfType<DisplayRating>().ToList();

    public static HeroMetadata FromDetail(ItemDetail detail, EpisodeCard? episode = null) =>
        Format(detail.ContentRating, episode?.HeroFacts ?? detail.CompactEpisodeFacts ?? detail.Facts, detail.Ratings,
            episode is null && detail.Type != "episode" ? detail.SourceTokens : SourceTokens("episode", detail.Genres));

    /// <summary>Request Detail (ui-pages.md B.2 item 11): year, runtime or seasons, rating, type and genres, the TMDB score.</summary>
    public static HeroMetadata FromRequest(Api.Models.RequestMediaDetail detail) =>
        Format(detail.ContentRating, Facts(detail.MediaType, detail.Year, detail.Runtime, detail.NumberOfSeasons),
            new[] { DetailFeed.OutOfTen("tmdb", "TMDB", detail.VoteAverage) }.OfType<DisplayRating>().ToList(),
            SourceTokens(detail.MediaType, detail.Genres));

    public static HeroMetadata FromEpisode(ItemDetail episode, ItemDetail? series, bool useSeriesRatings = true) =>
        Format(series?.ContentRating ?? episode.ContentRating, episode.CompactEpisodeFacts ?? episode.Facts,
            useSeriesRatings && series is { Ratings.Count: > 0 } ? series.Ratings : episode.Ratings,
            SourceTokens("episode", series?.Genres ?? episode.Genres));

    internal HeroMetadata FillMissing(HeroMetadata loaded)
    {
        // Facts() emits a year or air date, then a runtime or season count. A different value for a
        // fact already on the card is not a second fact.
        var leading = new List<string>(Leading);
        if (!leading.Any(fact => !IsLength(fact)) && loaded.Leading.FirstOrDefault(fact => !IsLength(fact)) is { } date)
            leading.Insert(0, date);
        if (!leading.Any(IsLength) && loaded.Leading.FirstOrDefault(IsLength) is { } length)
            leading.Add(length);

        var type = Trailing.FirstOrDefault() ?? loaded.Trailing.FirstOrDefault();
        var genres = Trailing.Skip(1).Concat(loaded.Trailing.Skip(1)).Distinct(StringComparer.OrdinalIgnoreCase).Take(2);
        return new(ContentRating ?? loaded.ContentRating, leading, loaded.Ratings,
            type is null ? [] : [type, .. genres]);
    }

    private static bool IsLength(string fact) => fact.EndsWith(" min", StringComparison.Ordinal)
        || fact.EndsWith('m') || fact.EndsWith(" Season", StringComparison.Ordinal)
        || fact.EndsWith(" Seasons", StringComparison.Ordinal);

    public static string EpisodeSynopsis(string? title, string? overview) =>
        string.Join(" · ", new[] { title, overview }.Where(part => !string.IsNullOrWhiteSpace(part)));

    private static HeroMetadata Format(string? rating, IReadOnlyList<string> facts, IReadOnlyList<DisplayRating> ratings, IReadOnlyList<string> tokens) =>
        new(string.IsNullOrWhiteSpace(rating) ? null : rating.Trim().ToUpperInvariant(), facts, ratings, tokens);

    /// <summary>TVDetailHero.sourceTokens: type and up to two genres.</summary>
    internal static IReadOnlyList<string> SourceTokens(string? type, IEnumerable<string>? genres)
    {
        var usableGenres = (genres ?? []).Where(genre => !string.IsNullOrWhiteSpace(genre));
        var label = type switch
        {
            "series" or "episode" => "TV Show",
            "movie" => "Movie",
            _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(type ?? string.Empty),
        };
        return string.IsNullOrWhiteSpace(label) ? usableGenres.Take(2).ToList() : [label, .. usableGenres.Take(2)];
    }

    internal static IReadOnlyList<string> EpisodeTokens(long? season, long? episode, string? genre = null) => new[]
    {
        season is null ? null : season == 0 ? "Specials" : $"Season {season}",
        episode is > 0 ? $"Episode {episode}" : null,
        genre,
    }.OfType<string>().ToList();

    /// <summary>TVDetailHero: release year and length, with the season count used for series.</summary>
    internal static IReadOnlyList<string> Facts(string? type, long? year, long? runtime, long? seasons = null, Microsoft.Kiota.Abstractions.Date? airDate = null)
    {
        var facts = new List<string>();
        if (airDate is { } aired)
            facts.Add(new DateOnly(aired.Year, aired.Month, aired.Day).ToString("MMM d, yyyy", CultureInfo.GetCultureInfo("en-US")));
        else if (year is > 0) facts.Add(year.Value.ToString(CultureInfo.InvariantCulture));
        if (type == "series")
        {
            if (seasons is > 0 and var count) facts.Add($"{count} Season{(count == 1 ? string.Empty : "s")}");
        }
        else if (BrowseFeed.Runtime(runtime) is { } length)
        {
            facts.Add(length);
        }

        return facts;
    }
}
