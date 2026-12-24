// The C# original of a card, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only: Rust gives a
// card the same facts. Left out: what only the XAML cards drew (a caption, the marquee's lines and badges), which Rust doesn't
// make.
using System.Collections.Immutable;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference;

/// <param name="Title">The movie or series title.</param>
/// <param name="EpisodeTitle">The episode's own title on episode cards.</param>
/// <param name="ImageUrl">Art for the card in its row's shape.</param>
/// <param name="BackdropUrl">Wide art for the hero.</param>
/// <param name="Progress">0..1 watched, for resumable cards.</param>
/// <param name="PlayContentId">What Play starts; the card itself when null.</param>
internal sealed record MediaCard(string ContentId, string Type, string Title, string? EpisodeTitle = null, string? Overview = null,
    Uri? ImageUrl = null, Uri? BackdropUrl = null, Uri? LogoUrl = null, double? Progress = null, string? PlayContentId = null,
    string? SeriesId = null)
{
    public ItemFlags Flags { get; init; } = new(false, false, false);

    /// <summary>A card of a row of collections: what it opens.</summary>
    public CollectionTarget? Collection { get; init; }

    public bool IsCollection => Collection is not null;

    public double? PositionSeconds { get; init; }

    /// <summary>The episodes a started, unfinished series or season has left; null otherwise.</summary>
    public int? EpisodesLeft { get; init; }

    public DateTimeOffset? ProgressUpdatedAt { get; init; }

    public HeroMetadata? CompactMetadata { get; init; }

    public string? OverlayResolution { get; init; }

    public string? OverlayAudioChannels { get; init; }

    /// <summary>What the badges can show.</summary>
    public IReadOnlyDictionary<string, CardOverlayValue> OverlayValues { get; init; } = ImmutableDictionary<string, CardOverlayValue>.Empty;

    /// <summary>The card as the app has it, for its menu, the reader, the player and the hero's details.</summary>
    public static implicit operator Browse.MediaCard(MediaCard card) => new(card.ContentId, card.Type, card.Title, card.EpisodeTitle,
        card.Overview, card.PlayContentId, card.SeriesId)
    {
        Flags = card.Flags,
        Collection = card.Collection,
        PositionSeconds = card.PositionSeconds,
        ProgressUpdatedAt = card.ProgressUpdatedAt,
        CompactMetadata = card.CompactMetadata,
        OverlayResolution = card.OverlayResolution,
        OverlayAudioChannels = card.OverlayAudioChannels,
    };
}
