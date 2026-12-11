using Bale.Core.Api.Models;

namespace Bale.Core.Detail;

public readonly record struct ResumePresentation(string? Remaining, double Fraction);

/// <summary>Plain-text presentation for the token-based hero.</summary>
public static class LayoutV2Editorial
{
    /// <summary>The metadata line's text; the rating boxes (<see cref="RatingBoxes(HeroMetadata?)"/>) follow it.</summary>
    public static string Metadata(HeroMetadata? metadata, int genres = int.MaxValue) => metadata is null ? string.Empty : Join(
        [.. metadata.Leading, metadata.ContentRating, .. metadata.Trailing.Skip(1).Take(genres)]);

    /// <summary>
    /// What the metadata line shows in <paramref name="width"/> (ui-pages.md B.1): all of it, else without the second
    /// score, else also without genres, down to the first; a score is never cut.
    /// </summary>
    /// <param name="textWidth">The text's width with that many genres.</param>
    /// <param name="boxesWidth">The width of that many score boxes with their dots.</param>
    public static (int Genres, int Boxes) FitMetadata(int genres, int boxes, double width, Func<int, double> textWidth,
        Func<int, double> boxesWidth)
    {
        bool Fits() => textWidth(genres) + boxesWidth(boxes) <= width;
        if (boxes > 1 && !Fits()) boxes = 1;
        while (genres > 1 && !Fits()) genres--;
        return (genres, boxes);
    }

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

    public static string? Quality(FileVersion? version)
    {
        if (version is null) return null;
        var height = version.VideoTracks?.FirstOrDefault(track => track.Height is > 0)?.Height
            ?? PlaybackFormatting.ResolutionRank(version.Resolution);
        return QualityForHeight(height);
    }

    /// <summary>"HD" from 720 lines, "4K" from 2160; null below that.</summary>
    public static string? QualityForHeight(long height) => height switch { >= 2160 => "4K", >= 720 => "HD", _ => null };

    public static ResumePresentation Resume(double? position, double? duration)
    {
        if (position is not (> 0 and var elapsed) || duration is not (> 0 and var total)
            || !double.IsFinite(elapsed) || !double.IsFinite(total) || elapsed >= total)
            return default;
        return new($"{Math.Max(1, Math.Ceiling((total - elapsed) / 60))} min left", elapsed / total);
    }

    public static string Join(params string?[] parts) => string.Join(" · ", parts.Where(part => !string.IsNullOrWhiteSpace(part)));
}
