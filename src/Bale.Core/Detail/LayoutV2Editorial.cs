namespace Bale.Core.Detail;

/// <summary>Plain-text presentation for the token-based hero.</summary>
public static class LayoutV2Editorial
{
    /// <summary>The metadata line's text; the rating boxes (<see cref="RatingBoxes(HeroMetadata?)"/>) follow it.</summary>
    public static string Metadata(HeroMetadata? metadata, int genres = int.MaxValue) => metadata is null ? string.Empty : Join(
        [.. metadata.Leading, metadata.ContentRating, .. metadata.Trailing.Skip(1).Take(genres)]);

    /// <summary>B.1 rating boxes after the metadata text: the first two of the title's ratings.</summary>
    public static IReadOnlyList<RatingBox> RatingBoxes(HeroMetadata? metadata) => Detail.RatingBoxes.Choose(metadata?.Ratings);

    /// <summary>
    /// The metadata line as plain text, for places that draw no boxes (the synopsis reader): the shown scores as
    /// "IMDb 7.6", the source's name and the score (DisplayRating.swift accessibilityText).
    /// </summary>
    public static string MetadataText(HeroMetadata? metadata) => metadata is null ? string.Empty : Join(
        [Metadata(metadata), .. Detail.RatingBoxes.Choose(metadata.Ratings)
            .Select(box => $"{box.SourceName} {box.Score}")]);

    public static string Details(string? credit, PlaybackSummaryValues summary) =>
        DetailsLine.Format(credit, summary.EditorialAudio, summary.EditorialSubtitles, summary.EditorialQuality);

    public static string Join(params string?[] parts) => string.Join(" · ", parts.Where(part => !string.IsNullOrWhiteSpace(part)));
}
