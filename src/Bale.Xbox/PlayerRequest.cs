using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Xbox;

/// <summary>A Detail selector handoff for the playable leaf, never a series/season container.</summary>
internal sealed record PlayerRequest(ItemDetail Detail, PlaybackSelection Selection, double? OverridePosition = null,
    bool SuppressResumeRewind = false)
{
    /// <summary>A lost session's renewal of a paused player starts paused (PlayerPage.SessionRenewal.cs).</summary>
    public bool StartPaused { get; init; }

    /// <summary>What went out for this play when the viewer asked for it (<see cref="BeginStart"/>). The player's first start takes it.</summary>
    public PlaybackHeadStart? HeadStart { get; init; }

    /// <summary>
    /// Opening a film sends up to three requests at once (range_stream.rs). Each saves the time a new connection takes, two to
    /// four trips to the server and back.
    /// </summary>
    private const int WarmedConnections = 3;

    /// <summary>
    /// Asks the server for a play while its title is still read and the player's page is made: neither changes the first question,
    /// nor the connections the film will use.
    /// </summary>
    public static PlaybackHeadStart BeginStart(SiloClient client)
    {
        for (var i = 0; i < WarmedConnections; i++) RustTransport.WarmConnection(client.Server);
        return client.Playback.BeginStart();
    }

#if DEBUG_SERVER
    internal Services.DebugPlayUrlRequest? DebugUrl { get; init; }
#endif
}
