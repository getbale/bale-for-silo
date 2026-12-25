namespace Bale.Core.Playback;

/// <summary>
/// A seekable, read-only media body and its diagnostics: the Rust <see cref="RustRangeStream"/>
/// (docs/rust-port.md, slice 7). The player and its stats read it through this type.
/// </summary>
public abstract class MediaRangeStream : Stream
{
    /// <summary>How far ahead Bale's older reader fetches; null for the engine's, which goes by the film's length.</summary>
    public abstract int? PrefetchBlocks { get; }
    public abstract bool SupportsRanges { get; }

    /// <summary>Reads that had to wait for the network; excludes those served from memory.</summary>
    public abstract long DemandWaits { get; }
    public abstract TimeSpan DemandWaitTime { get; }
    public abstract TimeSpan MaxDemandWaitTime { get; }

    /// <summary>Actual HTTP body bytes, including prefetch and skipped bytes; cache reads do not count.</summary>
    public abstract long DownloadedBytes { get; }

    /// <summary>Time inside HTTP body reads, summed across concurrent fetches.</summary>
    public abstract TimeSpan DownloadTime { get; }

    // Only the engine's reader has these; the older one leaves them 0.
    /// <summary>What is read ahead right now.</summary>
    public abstract long BufferedBytes { get; }
    /// <summary>The part of <see cref="DownloadedBytes"/> that came over HTTP/3.</summary>
    public abstract long Http3Bytes { get; }
    /// <summary>Requests sent again after a failure, and connections made anew.</summary>
    public abstract long Retries { get; }
    public abstract long Reconnects { get; }

    // Only the older reader has these two.
    public abstract long BlockAllocations { get; }
    public abstract long BlockReuses { get; }

    // Diagnostics only: counts, never offsets tied to URLs. PrefetchHits counts first use of ready prefetched blocks.
    public abstract long Reads { get; }
    public abstract long BlockFetches { get; }
    public abstract long CacheHits { get; }
    public abstract long PrefetchHits { get; }
    public abstract long BytesRead { get; }
    public abstract long SmallestRead { get; }

    /// <summary>
    /// A WinRT IRandomAccessStream that reads without managed code, as a raw ABI pointer owning one
    /// reference; 0 only outside Windows.
    /// </summary>
    public abstract nint CreateNativeRandomAccessStream();

    /// <summary>
    /// The latest read failed (not by disposal) and no read has succeeded since. A demuxer takes a failed
    /// read for the end of the file, so the player's MediaEnded checks this before it treats the end of
    /// the media as the end of the title.
    /// </summary>
    public abstract bool LastReadFailed { get; }

    /// <summary>
    /// Ends every waiting read now and lets later ones fail, from any thread, before the stream is disposed: a demuxer
    /// still opening the media returns instead of waiting out the network's retries.
    /// </summary>
    public abstract void StopReading();
}
