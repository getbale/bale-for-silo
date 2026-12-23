using Bale.Core.Browse;

namespace Bale.Core.Detail;

/// <summary>The full editorial text the synopsis reader shows for a landing's card; a title page's comes from Rust.</summary>
public sealed record SynopsisReaderContent(string Title, string? Facts, string? Tagline, string? Synopsis)
{
    public static SynopsisReaderContent FromCard(MediaCard card, ItemDetail? detail = null, bool fillPartialFacts = true)
    {
        var episode = card.Type == "episode";
        var title = episode ? NonBlank(card.EpisodeTitle) ?? NonBlank(detail?.Subtitle) ?? card.Title : card.Title;
        var metadata = card.CompactMetadata;
        if (detail is not null)
        {
            metadata = metadata is null ? HeroMetadata.FromDetail(detail)
                : fillPartialFacts ? metadata.FillMissing(HeroMetadata.FromDetail(detail))
                : metadata with { Ratings = detail.Ratings };
        }
        return new(title, NonBlank(LayoutV2Editorial.MetadataText(metadata)), NonBlank(detail?.Tagline),
            NonBlank(card.Overview) ?? NonBlank(detail?.Overview));
    }

    private static string? NonBlank(string? text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();
}
