// The C# original of a hero's metadata line, before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only.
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
