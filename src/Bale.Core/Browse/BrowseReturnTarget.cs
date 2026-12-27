namespace Bale.Core.Browse;

/// <summary>The card focus was on: its row's id and its own identity, with their places as fallbacks.</summary>
public sealed record BrowseReturnTarget(string SectionId, string ItemId, int SectionIndex, int ItemIndex);
