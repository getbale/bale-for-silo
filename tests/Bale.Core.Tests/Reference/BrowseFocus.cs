// The C# original, before the Rust port (docs/rust-port.md, "Rail model (phase 1)"), for differential tests only.
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal sealed record BrowseReturnTarget(string SectionId, string ItemId, int SectionIndex, int ItemIndex);
internal readonly record struct BrowseReturnPosition(int SectionIndex, int ItemIndex);

/// <summary>TvSkylineSectionFeed.kt: resolve against rendered rows, by identity before index.</summary>
internal static class BrowseFocus
{
    // TvMediaRow.kt includes Explore all as a focusable slot after the media cards.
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

    public static BrowseReturnPosition? Resolve(IReadOnlyList<MediaRow> rows, BrowseReturnTarget? target)
    {
        var visible = rows.Where(row => row.Cards.Count > 0).ToList();
        if (visible.Count == 0) return null;
        if (target is null) return new(0, 0);

        var sectionIndex = visible.FindIndex(row => row.Id == target.SectionId);
        var sameSection = sectionIndex >= 0;
        if (!sameSection) sectionIndex = Math.Clamp(target.SectionIndex, 0, visible.Count - 1);
        var section = visible[sectionIndex];
        // Changed after the port, with the Rust rule: the XAML rail dropped a row's repeated titles, the Rust page draws them
        // all, so each counts and the remembered place wins between two of the same.
        var keys = section.Cards.Select(card => CardKey(section, card)).ToList();
        if (section.OffersExploreAll) keys.Add(ExploreAllKey);

        // Home rows overlap. Never follow a removed section's title into a copy in another row.
        var remembered = Math.Clamp(target.ItemIndex, 0, keys.Count - 1);
        var itemIndex = !sameSection || keys[remembered] == target.ItemId ? remembered : keys.IndexOf(target.ItemId);
        return new(sectionIndex, itemIndex < 0 ? remembered : itemIndex);
    }
}
