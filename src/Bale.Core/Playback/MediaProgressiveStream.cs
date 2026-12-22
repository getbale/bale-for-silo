namespace Bale.Core.Playback;

/// <summary>
/// One forward-only media body, a <c>server_remux_progressive</c> response or HLS: reads never throw, and
/// <see cref="Faulted"/> tells an ended transport from the title's end. The Rust
/// <see cref="RustProgressiveStream"/> (docs/rust-port.md, slice 7 step 5); the player and its stats read it
/// through this type.
/// </summary>
public abstract class MediaProgressiveStream : Stream
{
    /// <summary>The response ended before the server finished it (abort, reset, stall), or was closed.</summary>
    public abstract bool Faulted { get; }

    /// <summary>The server ended the response cleanly: FFmpeg read the source to its end.</summary>
    public abstract bool Completed { get; }

    /// <summary>
    /// HLS: <see cref="Completed"/>, and no segment from the mount's start held media (native/bale-core/src/segment_media.rs).
    /// Silo answers segments past a finished transcode's real end with no media (silo-server 4bee8f8), so the mount started
    /// past the media's end: the title ended there.
    /// </summary>
    public abstract bool EndedWithoutMedia { get; }

    /// <summary>Downloaded bytes not yet handed to the demuxer.</summary>
    public abstract long BufferedBytes { get; }

    /// <summary>Actual HTTP body bytes received; same meaning as MediaRangeStream.DownloadedBytes.</summary>
    public abstract long DownloadedBytes { get; }

    /// <summary>Time inside HTTP body reads, excluding time the pump waited for a full buffer to drain.</summary>
    public abstract TimeSpan DownloadTime { get; }

    /// <summary>
    /// How fast the bodies arrived while they were arriving, HLS's slow-link evidence (<see cref="SegmentThroughput"/>):
    /// body bytes and the time inside the reads of each body (segment) that received for at least a second, its first
    /// read, which waited for the server, left out (native/bale-core/src/progressive_stream.rs, <c>Transfer</c>). Both
    /// from one reading.
    /// </summary>
    public abstract (long Bytes, TimeSpan Time) BodyTransfer { get; }

    /// <summary>
    /// A WinRT IInputStream that reads without managed code and never faults, as a raw ABI pointer
    /// owning one reference; 0 only outside Windows.
    /// </summary>
    public abstract nint CreateNativeInputStream();

    /// <summary>
    /// Ends every waiting read now and lets later ones fail, from any thread, before the stream is disposed: a demuxer
    /// still opening the media returns instead of waiting for the server.
    /// </summary>
    public abstract void StopReading();
}
