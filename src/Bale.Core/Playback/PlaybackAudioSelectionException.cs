namespace Bale.Core.Playback;

/// <summary>A fixed, safe diagnostic; never carries a native exception's media URL or headers.</summary>
public sealed class PlaybackAudioSelectionException(bool decoderUnsupported = false)
    : Exception("The requested source audio track could not be mounted and selected.")
{
    // silo-android common/player/video/AudioReconcile.kt uses this typed failure for original files.
    public const string Classification = "audio_track_selection_failed";
    public bool DecoderUnsupported { get; } = decoderUnsupported;

    public PlaybackFailureV3 Failure => new(Classification, Message) { AudioDecoderUnsupported = DecoderUnsupported };
}
