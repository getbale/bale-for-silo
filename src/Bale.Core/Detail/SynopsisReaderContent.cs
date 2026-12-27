namespace Bale.Core.Detail;

/// <summary>The full editorial text the synopsis reader shows, which Rust gives.</summary>
public sealed record SynopsisReaderContent(string Title, string? Facts, string? Tagline, string? Synopsis);
