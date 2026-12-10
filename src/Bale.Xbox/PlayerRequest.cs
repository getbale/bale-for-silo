using Bale.Core.Detail;

namespace Bale.Xbox;

/// <summary>A Detail selector handoff for the playable leaf, never a series/season container.</summary>
internal sealed record PlayerRequest(ItemDetail Detail, PlaybackSelection Selection, double? OverridePosition = null,
    bool SuppressResumeRewind = false)
{
    /// <summary>A lost session's renewal of a paused player starts paused (PlayerPage.SessionRenewal.cs).</summary>
    public bool StartPaused { get; init; }

#if DEBUG_SERVER
    internal Services.DebugPlayUrlRequest? DebugUrl { get; init; }
#endif
}
