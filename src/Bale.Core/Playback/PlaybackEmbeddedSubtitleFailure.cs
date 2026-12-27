
namespace Bale.Core.Playback;

/// <summary>
/// A native embedded subtitle selection the player could not mount (silo-server
/// docs/architecture/playback-protocol-v3.md, "A confirmed native selection failure"; silo-apple
/// PlayerViewModel.swift protocolV3LoadFailureRecovery). The recovery is one <c>failure_recovery</c>
/// replan with this classification: the server then disables native selection for the rest of the
/// attempt and answers with the same video route and an executable fallback (extracted sidecar or
/// burn-in). When it is sent is Rust's (native/bale-core/src/player_subtitles/in_file.rs).
/// </summary>
public static class PlaybackEmbeddedSubtitleFailure
{
    // silo-server internal/playback/protocol_v3.go FailureSubtitleEmbeddedFailedV3.
    public const string Classification = "subtitle_embedded_failed";

    /// <summary>A fixed message; never carries a native exception's text, a URL or a track title.</summary>
    public static PlaybackFailureV3 Failure { get; } = new(Classification, "The selected embedded subtitle could not be mounted.");

    public static bool Is(PlaybackFailureV3? failure) => failure?.Classification == Classification;
}
