namespace Bale.Core.Tests.Reference;

// Unmodified C# originals of PlanThroughput and SegmentThroughput before the Rust port,
// kept for differential testing.

internal sealed class PlanThroughputReference
{
    public const int MinKbps = 100;
    public const int MaxKbps = 1_000_000;
    public const double MinReceivingMs = 1_000;
    public const long WindowMs = 1_000;
    public const long MaxWindowMs = 3_000;

    private object? _source;
    private long _lastBytes;
    private bool _windowOpen;
    private long _windowStartMs;
    private long _windowBytes;
    private long _bytes;
    private long _ms;

    public void Reset()
    {
        _source = null;
        _lastBytes = 0;
        _windowOpen = false;
        _windowStartMs = 0;
        _windowBytes = 0;
        _bytes = 0;
        _ms = 0;
    }

    public void Observe(object source, long downloadedBytes, long nowMs)
    {
        ArgumentNullException.ThrowIfNull(source);
        if (!_windowOpen)
        {
            OpenWindow(source, downloadedBytes, nowMs);
            return;
        }
        if (nowMs < _windowStartMs)
        {
            OpenWindow(source, downloadedBytes, nowMs);
            return;
        }
        if (!ReferenceEquals(source, _source))
        {
            _source = source;
            _lastBytes = 0;
        }
        if (downloadedBytes < _lastBytes)
        {
            _lastBytes = downloadedBytes;
        }
        else
        {
            _windowBytes += downloadedBytes - _lastBytes;
            _lastBytes = downloadedBytes;
        }

        var elapsed = nowMs - _windowStartMs;
        if (elapsed < WindowMs) return;
        if (elapsed <= MaxWindowMs && _windowBytes > 0)
        {
            _bytes += _windowBytes;
            _ms += elapsed;
        }
        _windowStartMs = nowMs;
        _windowBytes = 0;
    }

    private void OpenWindow(object source, long downloadedBytes, long nowMs)
    {
        _source = source;
        _lastBytes = downloadedBytes;
        _windowOpen = true;
        _windowStartMs = nowMs;
        _windowBytes = 0;
    }

    public int? Kbps
    {
        get
        {
            if (_ms < MinReceivingMs || _bytes <= 0) return null;
            var kbps = _bytes * 8.0 / _ms;
            if (!double.IsFinite(kbps) || kbps < MinKbps) return null;
            return (int)Math.Min(MaxKbps, Math.Floor(kbps));
        }
    }

    public long Bytes => _bytes;
}

internal sealed class SegmentThroughputReference
{
    private object? _source;
    private long _lastBytes;
    private long _lastUs;
    private long _bytes;
    private long _us;

    public void Reset()
    {
        _bytes = 0;
        _us = 0;
    }

    public void Observe(object source, long transferBytes, TimeSpan transferTime)
    {
        ArgumentNullException.ThrowIfNull(source);
        var us = transferTime.Ticks / TimeSpan.TicksPerMicrosecond;
        if (!ReferenceEquals(source, _source))
        {
            _source = source;
            _lastBytes = 0;
            _lastUs = 0;
        }
        if (transferBytes >= _lastBytes && us >= _lastUs)
        {
            _bytes += transferBytes - _lastBytes;
            _us += us - _lastUs;
        }
        _lastBytes = transferBytes;
        _lastUs = us;
    }

    public int? Kbps
    {
        get
        {
            if (_us < PlanThroughputReference.MinReceivingMs * 1_000 || _bytes <= 0) return null;
            var kbps = _bytes * 8_000.0 / _us;
            if (!double.IsFinite(kbps) || kbps < PlanThroughputReference.MinKbps) return null;
            return (int)Math.Min(PlanThroughputReference.MaxKbps, Math.Floor(kbps));
        }
    }

    public long Bytes => _bytes;

    public TimeSpan Time => TimeSpan.FromMicroseconds(_us);
}
