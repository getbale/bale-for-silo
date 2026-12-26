// The C# original of a landing's row, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only.
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal enum CardShape
{
    /// <summary>2:3 poster art: movies and series.</summary>
    Poster,

    /// <summary>16:9 art with a progress bar: Continue Watching and Next Up.</summary>
    Landscape,
}

internal sealed record MediaRow(string Id, string Title, string SectionType, bool Featured, CardShape Shape, IReadOnlyList<MediaCard> Cards)
{
    /// <summary>SectionRowLimits.kt: full sections live on their paged "Explore all" screen.</summary>
    public const int CardsPerRow = 20;

    /// <summary>Only server-defined Home/library sections have a full section page; discovery rows do not.</summary>
    public SectionBrowseSource? ExploreSource { get; init; }

    /// <summary>The library its titles open in.</summary>
    public string? OpensIn { get; init; }

    /// <summary>The section's <c>total_count</c>; 0 when absent, which proves nothing.</summary>
    public long TotalCount { get; init; }

    /// <summary>The section's <c>item_limit</c>; 0 when absent.</summary>
    public long ItemLimit { get; init; }

    /// <summary>
    /// tvOS SectionRow.swift showsWholeSection (owner 2026-12-04: match tvOS): only Continue Watching and In Progress
    /// count their own list. Next Up keeps Explore all, because it is cut at its limit before dismissed series are
    /// dropped (Android's SectionRowLimits.kt also counts Next Up). The row must report a total no larger than its
    /// cards and hold fewer cards than its limit (item_limit when positive, capped at 20), because a row filled to
    /// its limit was cut there.
    /// </summary>
    public bool ShowsWholeList
    {
        get
        {
            if (SectionType.Trim().ToLowerInvariant() is not ("continue_watching" or "in_progress")) return false;
            var limit = ItemLimit > 0 ? Math.Min(CardsPerRow, ItemLimit) : CardsPerRow;
            return Cards.Count < limit && TotalCount >= 1 && TotalCount <= Cards.Count;
        }
    }

    // SectionRowLimits.kt offersExploreAll: even a short row can have titles hidden by Home's cross-row
    // deduplication, unless it is a playback row known to hold its whole list.
    // TvSkylineSectionFeed.kt: a row of collections shows every card and has no Explore all.
    public bool OffersExploreAll => ExploreSource is not null && !Featured && !IsCollectionRow && Cards.Count > 0 && !ShowsWholeList;

    /// <summary>A row whose cards are collections, not titles (<c>collection_posters</c>).</summary>
    public bool IsCollectionRow => SectionType == CollectionRowsReference.SectionType;
}

/// <summary>A Home row, or a row on a particular library page.</summary>
internal sealed record SectionBrowseSource(string SectionId, string Title, string? LibraryId = null, string? MediaScope = null);

internal static class SectionBrowseSourceReference
{
    public static bool MatchesMediaScope(string? MediaScope, string? type) => MediaScope switch
    {
        "movie" => type?.Trim().ToLowerInvariant() is "movie" or "movies" or "film",
        "series" => type?.Trim().ToLowerInvariant() is "series" or "show" or "shows" or "tv" or "episode",
        _ => true,
    };
}
