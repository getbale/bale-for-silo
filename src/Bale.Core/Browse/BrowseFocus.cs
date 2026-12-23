namespace Bale.Core.Browse;

/// <summary>The card focus was on: its row's id and its own identity, with their places as fallbacks.</summary>
public sealed record BrowseReturnTarget(string SectionId, string ItemId, int SectionIndex, int ItemIndex);

/// <summary>The identities focus remembers; Rust finds them again in other rows (<see cref="LandingRows.Focus"/>).</summary>
public static class BrowseFocus
{
    // TvMediaRow.kt includes Explore all as a focusable slot after the deduplicated media cards.
    public const string ExploreAllKey = "\0explore-all";

    /// <summary>
    /// A card's identity in its row (TvMediaRow.kt, Android 45a869871): a progress row keys an episode by its
    /// series, so when Continue Watching or Next Up moves a show on to its next episode the card updates in place
    /// and focus stays on the show; every other card is its content.
    /// </summary>
    public static string CardKey(MediaRow row, MediaCard card) =>
        CardMenu.IsProgressRow(row.SectionType) && card.Type.Trim().Equals("episode", StringComparison.OrdinalIgnoreCase)
            && !string.IsNullOrWhiteSpace(card.SeriesId)
            ? "\0series:" + card.SeriesId
            : card.ContentId;
}
