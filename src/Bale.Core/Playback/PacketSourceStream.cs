using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Playback;

public sealed class PacketSourceOpenException(int status, long netError)
    : IOException(FormattableString.Invariant($"Packet source open failed ({status}, {netError})."))
{
    public int Status { get; } = status;
    public long NetError { get; } = netError;
}

/// <summary>A packet source and its authenticated HTTP transport.</summary>
public sealed class PacketSourceStream : MediaProgressiveStream
{
    private const int EndEmpty = 2;
    private readonly object _gate = new();
    private readonly PacketSourceHandle _handle;
    private NativeHeaderRefresh? _refresh;
    private volatile bool _disposed;
    private bool _openedEmpty;
    private NativeStats _final;

    private PacketSourceStream(PacketSourceHandle handle) => _handle = handle;

    internal static async Task<PacketSourceStream> OpenAsync(PlaybackMedia media, nint api, double startSeconds,
        double toleranceSeconds, CancellationToken ct)
    {
        var start = checked((long)(startSeconds * 1_000_000));
        var tolerance = checked((ulong)(toleranceSeconds * 1_000_000));
        var headers = await media.NativeHeadersAsync(ct).ConfigureAwait(false);
        ct.ThrowIfCancellationRequested();
        var stream = new PacketSourceStream(Create(media, api, start, tolerance, NativeHeaderRefresh.Json(headers)));
        try
        {
            stream.StartRefresh(media, headers);
            (int status, NativeInfo info) result;
            using (ct.Register(static state => ((PacketSourceStream)state!).CloseHandle(), stream))
                result = await Task.Run(stream.WaitOpen).ConfigureAwait(false);
            ct.ThrowIfCancellationRequested();

            if (result.status == EndEmpty)
            {
                stream._openedEmpty = true;
                return stream;
            }
            if (result.status != 0) throw new PacketSourceOpenException(result.status, stream.Stats.NetError);
            stream.ListPositionSeconds = result.info.ListPositionUs / 1_000_000d;
            stream.LandedSeconds = result.info.LandedUs / 1_000_000d;
            stream.DurationSeconds = result.info.DurationUs == long.MinValue ? null : result.info.DurationUs / 1_000_000d;
            return stream;
        }
        catch
        {
            stream.Dispose();
            throw;
        }
    }

    private static unsafe PacketSourceHandle Create(PlaybackMedia media, nint api, long start, ulong tolerance, byte[] headers)
    {
        BaleCoreNative.EnsureLoaded();
        var url = Encoding.UTF8.GetBytes(NativeAddress.Of(media.Uri));
        var server = Encoding.UTF8.GetBytes(NativeAddress.Of(media.Server));
        nint raw = 0;
        fixed (byte* urlPointer = url)
        fixed (byte* serverPointer = server)
        fixed (byte* headersPointer = headers)
        {
            var status = bale_core_packet_source_create(api, urlPointer, (nuint)url.Length, serverPointer, (nuint)server.Length,
                headersPointer, (nuint)headers.Length, start, tolerance, &raw);
            if (status != 0) throw new PacketSourceOpenException(status, 0);
        }
        var handle = new PacketSourceHandle();
        Marshal.InitHandle(handle, raw);
        return handle;
    }

    private unsafe void StartRefresh(PlaybackMedia media, IReadOnlyList<KeyValuePair<string, string>> headers)
    {
        _refresh = new NativeHeaderRefresh(media, headers, SetHeaders);
        _refresh.Start(context => bale_core_packet_source_set_refresh(_handle, NativeHeaderRefresh.Callback, context));
    }

    private unsafe void SetHeaders(byte[] json)
    {
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            fixed (byte* pointer = json) bale_core_packet_source_set_headers(_handle, pointer, (nuint)json.Length);
        }
    }

    private unsafe (int, NativeInfo) WaitOpen()
    {
        NativeInfo info = default;
        return (bale_core_packet_source_wait_open(_handle, &info), info);
    }

    private void CloseHandle() => bale_core_packet_source_close(_handle);

    /// <summary>A borrowed source pointer. Hold the stream alive until the consumer takes its own reference.</summary>
    public nint Source
    {
        get
        {
            lock (_gate)
                return _disposed || _openedEmpty ? 0 : bale_core_packet_source_pointer(_handle);
        }
    }

    /// <summary>Retains the native handle while a consumer uses the source pointer.</summary>
    public IDisposable Hold()
    {
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            return new HandleHold(_handle);
        }
    }

    public double ListPositionSeconds { get; private set; }
    public double LandedSeconds { get; private set; }
    public double? DurationSeconds { get; private set; }

    private unsafe NativeStats ReadStats()
    {
        NativeStats stats = default;
        bale_core_packet_source_stats(_handle, &stats);
        return stats;
    }

    private NativeStats Stats
    {
        get
        {
            lock (_gate)
                return _disposed ? _final : ReadStats();
        }
    }

    public string State
    {
        get
        {
            var stats = Stats;
            return FormattableString.Invariant($"phase {stats.Phase} status {stats.Status} net {stats.NetError} queued {stats.QueuedUs / 1000} ms");
        }
    }

    public bool ContentFailed => Stats.Status is -2 or -3 or -9;
    public override bool Faulted => !_openedEmpty && Stats.Faulted != 0;
    public override bool Completed => _openedEmpty || Stats.Completed != 0;
    public override bool EndedWithoutMedia => _openedEmpty || Stats.NoMedia != 0;
    public override long BufferedBytes => (long)Stats.BufferedBytes;
    public override long DownloadedBytes => (long)Stats.DownloadedBytes;
    public override TimeSpan DownloadTime => TimeSpan.FromMicroseconds(Stats.DownloadUs);
    public override (long Bytes, TimeSpan Time) BodyTransfer
    {
        get
        {
            var stats = Stats;
            return ((long)stats.TransferBytes, TimeSpan.FromMicroseconds(stats.TransferUs));
        }
    }

    public override bool CanRead => !_disposed;
    public override bool CanSeek => false;
    public override bool CanWrite => false;
    public override long Length => throw new NotSupportedException();
    public override long Position { get => 0; set => throw new NotSupportedException(); }
    public override int Read(Span<byte> buffer) => 0;
    public override int Read(byte[] buffer, int offset, int count) => 0;
    public override nint CreateNativeInputStream() => 0;
    public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
    public override void SetLength(long value) => throw new NotSupportedException();
    public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();
    public override void Flush() { }

    public override void StopReading()
    {
        lock (_gate)
            if (!_disposed) CloseHandle();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            lock (_gate)
            {
                if (!_disposed)
                {
                    CloseHandle();
                    _final = ReadStats();
                    _refresh?.Dispose();
                    _disposed = true;
                    _handle.Dispose();
                }
            }
        }
        base.Dispose(disposing);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeInfo
    {
        public uint TrackCount;
        public long LandedUs, ListPositionUs, DurationUs;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeStats
    {
        public ulong DownloadedBytes, DownloadUs, BufferedBytes, Position, Faulted, Completed, NoMedia, TransferBytes, TransferUs;
        public int Status;
        public uint Phase;
        public long NetError;
        public ulong QueuedUs;
    }

    private sealed class HandleHold : IDisposable
    {
        private PacketSourceHandle? _handle;

        public HandleHold(PacketSourceHandle handle)
        {
            bool added = false;
            handle.DangerousAddRef(ref added);
            _handle = handle;
        }

        public void Dispose() => Interlocked.Exchange(ref _handle, null)?.DangerousRelease();
    }

    private sealed class PacketSourceHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
    {
        protected override bool ReleaseHandle()
        {
            bale_core_packet_source_destroy(handle);
            return true;
        }
    }

    private const string Library = "bale_native";
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_core_packet_source_create(nint api, byte* url, nuint urlLength, byte* server, nuint serverLength, byte* headers, nuint headersLength, long start, ulong tolerance, nint* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_core_packet_source_wait_open(PacketSourceHandle handle, NativeInfo* info);
    [DllImport(Library, ExactSpelling = true)] private static extern nint bale_core_packet_source_pointer(PacketSourceHandle handle);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_core_packet_source_stats(PacketSourceHandle handle, NativeStats* stats);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_core_packet_source_set_headers(PacketSourceHandle handle, byte* headers, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_core_packet_source_set_refresh(PacketSourceHandle handle, delegate* unmanaged[Cdecl]<nint, ulong, void> callback, nint context);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_core_packet_source_close(PacketSourceHandle handle);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_core_packet_source_destroy(nint handle);
}
