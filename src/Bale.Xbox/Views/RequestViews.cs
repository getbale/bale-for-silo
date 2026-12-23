namespace Bale.Xbox.Views;

// The Frame journal retains this per-entry snapshot; recommendations push distinct instances.
public sealed record RequestDetailEntry(string MediaType, long TmdbId)
{
    public string FocusArea { get; set; } = "primary";
    public string? RecommendationKey { get; set; }
}
