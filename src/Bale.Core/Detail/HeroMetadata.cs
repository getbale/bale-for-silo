using System.Globalization;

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

    public static HeroMetadata FromDetail(ItemDetail detail) =>
        Format(detail.ContentRating, detail.CompactEpisodeFacts ?? detail.Facts, detail.Ratings,
            detail.Type != "episode" ? detail.SourceTokens : SourceTokens("episode", detail.Genres));

    public static HeroMetadata FromEpisode(ItemDetail episode, ItemDetail? series, bool useSeriesRatings = true) =>
        Format(series?.ContentRating ?? episode.ContentRating, episode.CompactEpisodeFacts ?? episode.Facts,
            useSeriesRatings && series is { Ratings.Count: > 0 } ? series.Ratings : episode.Ratings,
            SourceTokens("episode", series?.Genres ?? episode.Genres));

    internal HeroMetadata FillMissing(HeroMetadata loaded)
    {
        // The leading facts are a year or air date, then a runtime or season count. A different value for a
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
}
