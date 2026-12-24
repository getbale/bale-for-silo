using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>One mounted audio track, in the player's AudioTracks order, not catalog order.</summary>
public sealed record MountedPlaybackAudioTrack(int? StreamIndex, string? Language, string? Codec,
    long? Channels, string? EmbeddedTitle, bool Decodable);

/// <summary>A fixed, safe diagnostic; never carries a native exception's media URL or headers.</summary>
public sealed class PlaybackAudioSelectionException(bool decoderUnsupported = false)
    : Exception("The requested source audio track could not be mounted and selected.")
{
    // silo-android common/player/video/AudioReconcile.kt uses this typed failure for original files.
    public const string Classification = "audio_track_selection_failed";
    public bool DecoderUnsupported { get; } = decoderUnsupported;

    public PlaybackFailureV3 Failure => new(Classification, Message) { AudioDecoderUnsupported = DecoderUnsupported };
}

/// <summary>
/// AudioReconcile.kt's catalog-to-mounted reconciliation and confirmation for untouched originals.
/// The same selector can be used at opening or by a future in-player audio picker.
/// </summary>
public static class PlaybackOriginalAudioSelection
{
    /// <param name="fileId">The original that plays, one of <paramref name="files"/>.</param>
    public static int Select(long? planIndex, TitleFiles files, string? fileId,
        IReadOnlyList<MountedPlaybackAudioTrack> mounted, bool ffmpeg, Action<int> select, Func<int> selectedIndex)
    {
        try
        {
            var index = ResolveIndex(planIndex, files, fileId, mounted, ffmpeg);
            if (index < 0) return index; // A proven video-only file.
            // The open already chose it (bale_audio_ordinal): switching again from position 0 makes Media Foundation
            // re-seek forever (12-08). AudioTracks order differs, but the index was mapped by stream index above.
            if (selectedIndex() != index) select(index);
            if (selectedIndex() != index) throw new PlaybackAudioSelectionException();
            return index;
        }
        catch (PlaybackAudioSelectionException) { throw; }
        catch (Exception) { throw new PlaybackAudioSelectionException(); }
    }

    /// <summary>The FFmpeg option that opens a direct play with the planned audio as its default track.</summary>
    public const string OpenOrdinalKey = "bale_audio_ordinal";

    /// <summary>
    /// The catalog ordinal to pass as <see cref="OpenOrdinalKey"/>, or null to keep FFmpeg's best stream. Only an
    /// untouched original carries every audio stream; Silo's catalog lists them in container order, which the
    /// wrapper's ordinal counts too. The after-open <see cref="Select"/> still proves the identity by stream index.
    /// </summary>
    public static int? OpenOrdinal(string? delivery, long? planIndex, int? catalogCount) =>
        string.Equals(delivery, "original_http", StringComparison.Ordinal) && planIndex is { } ordinal
            && ordinal >= 0 && catalogCount is { } count && ordinal < count && ordinal <= 65535
            ? (int)ordinal : null;

    /// <summary>
    /// The mounted index to select, or -1 for a proven video-only file. FFmpeg mounts map by stream
    /// order over the complete inventory; Windows mounts need one unique language/codec/channels/title
    /// identity in both inventories. Implemented in Rust (native/bale-core/src/audio_selection.rs).
    /// </summary>
    public static int ResolveIndex(long? planIndex, TitleFiles files, string? fileId,
        IReadOnlyList<MountedPlaybackAudioTrack> mounted, bool ffmpeg)
    {
        var outcome = files.Ask("audio_selection.resolve_index", writer =>
        {
            writer.Number("plan_index", planIndex);
            writer.Text("file", fileId);
            writer.WriteStartArray("mounted");
            foreach (var track in mounted)
            {
                writer.WriteStartObject();
                writer.Number("stream_index", track.StreamIndex);
                writer.Text("language", track.Language);
                writer.Text("codec", track.Codec);
                writer.Number("channels", track.Channels);
                writer.Text("embedded_title", track.EmbeddedTitle);
                writer.WriteBoolean("decodable", track.Decodable);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteBoolean("ffmpeg", ffmpeg);
        }, BaleCoreJson.Default.AudioSelectionOutcome);
        return outcome.Failed is { } failed
            ? throw new PlaybackAudioSelectionException(failed.DecoderUnsupported)
            : outcome.Index!.Value;
    }
}
