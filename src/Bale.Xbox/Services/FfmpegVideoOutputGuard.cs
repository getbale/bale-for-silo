using System.Collections.Concurrent;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Playback;
using FFmpegInteropX;
using static Bale.Xbox.Services.FfmpegVideoOutputGuardNative;

namespace Bale.Xbox.Services;

/// <summary>Owns the native guard subscribed after the FFmpeg wrapper's sample handler.</summary>
internal sealed partial class FfmpegVideoOutputGuard : IDisposable
{
    private static readonly ConcurrentDictionary<long, FfmpegVideoOutputGuard> Active = new();
    private static long _nextId;
    private readonly long _id = Interlocked.Increment(ref _nextId);
    private readonly object _gate = new();
    private readonly Action _failed;
    private nint _handle;
    private bool _disposed;

    internal FfmpegVideoOutputGuard(FFmpegMediaSource source, Action failed, bool toneMap = true, int? baseLayerStreamIndex = null,
        bool allowNv12 = false, bool nv12Requested = false, bool softwareStage = false)
        : this(source, failed, null, toneMap, baseLayerStreamIndex, allowNv12, nv12Requested, softwareStage)
    {
    }

    internal unsafe FfmpegVideoOutputGuard(FFmpegMediaSource source, Action failed, Rav1gOutputCheck? rav1g, bool toneMap = true,
        int? baseLayerStreamIndex = null, bool allowNv12 = false, bool nv12Requested = false, bool softwareStage = false)
    {
        _failed = failed;
        var options = new Options
        {
            Flags = (toneMap ? Flags.ToneMap : 0)
                | (baseLayerStreamIndex.HasValue ? Flags.BaseLayer : 0)
                | (softwareStage ? Flags.SoftwareStage : 0)
                | (rav1g is not null ? Flags.Rav1g : 0)
                | (rav1g?.SdrDisplay == true ? Flags.SdrDisplay : 0)
                | ((rav1g?.AllowNv12Stage ?? allowNv12) ? Flags.AllowNv12 : 0)
                | ((rav1g?.Nv12Requested ?? nv12Requested) ? Flags.Nv12Requested : 0),
            BaseLayer = baseLayerStreamIndex.GetValueOrDefault(),
            BitDepth = rav1g?.Source.BitDepth ?? long.MinValue,
            Primaries = rav1g?.Source.Primaries is uint primaries ? primaries : -1L,
            Transfer = rav1g?.Source.Transfer is uint transfer ? transfer : -1L,
            Matrix = rav1g?.Source.Matrix is uint matrix ? matrix : -1L,
        };
        nint ffmpeg = 0;
        nint mss = 0;
        try
        {
            ffmpeg = WinRT.MarshalInspectable<object>.FromManaged(source);
            mss = WinRT.MarshalInspectable<object>.FromManaged(source.GetMediaStreamSource());
            Active[_id] = this;
            nint handle = 0;
            var hr = bale_video_output_guard_create(ffmpeg, mss, &options, _id, &OnFailure, &handle);
            _handle = handle;
            if (hr < 0) Marshal.ThrowExceptionForHR(hr);
            if (_handle == 0) throw new InvalidOperationException("Cannot attach the video output guard.");
            if (rav1g is not null) rav1g.Guard = this;
        }
        catch
        {
            Dispose();
            throw;
        }
        finally
        {
            if (mss != 0) Marshal.Release(mss);
            if (ffmpeg != 0) Marshal.Release(ffmpeg);
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnFailure(long id)
    {
        try
        {
            if (Active.TryGetValue(id, out var guard)) guard.ReportFailure();
        }
        catch { } // Never let a managed exception escape the native event.
    }

    private void ReportFailure()
    {
        lock (_gate)
        {
            if (_disposed) return;
            if (_handle != 0) DrainLog(_handle);
            _failed();
        }
    }

    internal Stats ReadStats()
    {
        lock (_gate)
        {
            return _handle == 0 ? new Stats { GpuEngine = -1 } : bale_video_output_guard_stats(_handle);
        }
    }

    internal void FlushLog()
    {
        lock (_gate)
        {
            if (_handle != 0) DrainLog(_handle);
        }
    }

    private static unsafe void DrainLog(nint handle)
    {
        Span<byte> line = stackalloc byte[512];
        fixed (byte* output = line)
        {
            while (bale_video_output_guard_log(handle, output, (nuint)line.Length) is var count && count != 0)
            {
                try { Log.Info(Encoding.UTF8.GetString(line[..(int)count])); }
                catch { } // Logging is best-effort during playback and teardown.
            }
        }
    }

    public void Dispose()
    {
        nint handle;
        lock (_gate)
        {
            if (_disposed) return;
            _disposed = true;
            Active.TryRemove(_id, out _);
            handle = _handle;
            _handle = 0;
        }
        // Unsubscribe outside the gate. A delegate already running may be entering OnFailure.
        if (handle != 0)
        {
            try { DrainLog(handle); }
            finally { bale_video_output_guard_destroy(handle); }
        }
    }
}

internal sealed class Rav1gOutputCheck(Av1SourceFacts source, bool sdrDisplay, bool allowNv12Stage, bool nv12Requested = false)
{
    internal Av1SourceFacts Source { get; } = source;
    internal bool SdrDisplay { get; } = sdrDisplay;
    internal bool AllowNv12Stage { get; } = allowNv12Stage;
    internal bool Nv12Requested { get; } = nv12Requested;
    internal FfmpegVideoOutputGuard? Guard { get; set; }

    internal (string? Verdict, bool? GpuEngine) Read()
    {
        if (Guard is null) return (null, null);
        var stats = Guard.ReadStats();
        var verdict = stats.Verdict switch
        {
            1 => "direct",
            2 => "stage",
            3 => "dav1d",
            4 => "reject",
            _ => null,
        };
        return (verdict, stats.GpuEngine >= 0 ? stats.GpuEngine == 1 : null);
    }
}
