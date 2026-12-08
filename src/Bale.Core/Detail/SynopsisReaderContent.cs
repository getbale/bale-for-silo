using Bale.Core.Browse;

namespace Bale.Core.Detail;

/// <summary>The full editorial text shared by Detail and the landing card menu.</summary>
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

    public static SynopsisReaderContent FromDetail(ItemDetail detail, EpisodeCard? episode = null, ItemDetail? routedEpisode = null)
    {
        var item = routedEpisode ?? detail;
        var title = episode?.Title ?? (item.Type == "episode" ? NonBlank(item.Subtitle) ?? item.Title : item.Title);
        var metadata = routedEpisode is null ? HeroMetadata.FromDetail(detail, episode)
            : HeroMetadata.FromEpisode(routedEpisode, detail, useSeriesRatings: false);
        return new(title, NonBlank(LayoutV2Editorial.MetadataText(metadata)), episode is null ? NonBlank(item.Tagline) : null,
            NonBlank(episode is null ? item.Overview : episode.Overview));
    }

    private static string? NonBlank(string? text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();
}
