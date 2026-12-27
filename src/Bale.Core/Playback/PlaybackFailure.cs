namespace Bale.Core.Playback;

/// <summary>What the player knows of something that failed. The recovery is asked for with it (<see cref="PlaybackAttempt.AskForRecoveryAsync"/>).</summary>
/// <param name="Classification">The server's word for it.</param>
public sealed record PlaybackFailureV3(string Classification, string? Message = null)
{
    /// <summary>The picked track's decoder can't take it. Not told to the server: the play no longer offers that codec.</summary>
    public bool AudioDecoderUnsupported { get; init; }
}
