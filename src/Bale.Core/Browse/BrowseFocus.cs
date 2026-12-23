namespace Bale.Core.Browse;

/// <summary>The card focus was on: its row's id and its own identity, with their places as fallbacks.</summary>
public sealed record BrowseReturnTarget(string SectionId, string ItemId, int SectionIndex, int ItemIndex);

/// <summary>What focus remembers besides the cards; Rust finds it again in other rows (<see cref="LandingRows.Focus"/>).</summary>
public static class BrowseFocus
{
    // TvMediaRow.kt includes Explore all as a focusable slot after the media cards.
    public const string ExploreAllKey = "\0explore-all";
}
