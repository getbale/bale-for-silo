using Bale.Core.Layout;

namespace Bale.Core.Detail;

/// <summary>
/// One score box on the metadata line. <see cref="SourceName"/> is the server's plain-text source name ("IMDb", "RT");
/// the box shows it only when <see cref="ShowsName"/> (an unknown source, or two shown sources sharing colours).
/// </summary>
public sealed record RatingBox(string Source, string SourceName, bool ShowsName, string Score, RatingColors Colors)
{
    /// <summary>The box's text: "7.6", or "RT 95%" when the name shows.</summary>
    public string Text => ShowsName ? $"{SourceName} {Score}" : Score;
}

/// <summary>
/// ui-pages.md B.1 "Ratings on the metadata line" (owner 12-08): at most two scores, the first two the server lists
/// for the title in the server's order (Silo's own are IMDb then TMDB, models/rating_sources.go), each in its source's
/// colours. The score keeps the server's scale and formatting (DisplayRating.swift: clients render <c>display</c>
/// verbatim).
/// </summary>
public static class RatingBoxes
{
    public const int MaxShown = 2;

    public static IReadOnlyList<RatingBox> Choose(IEnumerable<DisplayRating>? ratings)
    {
        var shown = (ratings ?? [])
            .Where(rating => !string.IsNullOrWhiteSpace(rating.Display))
            .Take(MaxShown)
            .ToList();
        var colors = shown.Select(rating => LayoutColors.Rating(LayoutColors.RatingKey(rating.Source))).ToList();
        var boxes = new List<RatingBox>(shown.Count);
        for (int i = 0; i < shown.Count; i++)
        {
            var rating = shown[i];
            bool unknown = LayoutColors.RatingKey(rating.Source) == LayoutColors.OtherRatingSource;
            bool sharesColors = colors.Where((_, j) => j != i).Contains(colors[i]);
            var name = !string.IsNullOrWhiteSpace(rating.Name) ? rating.Name.Trim() : rating.Source.Trim();
            boxes.Add(new(rating.Source, name, (unknown || sharesColors) && name.Length > 0, rating.Display.Trim(), colors[i]));
        }
        return boxes;
    }
}
