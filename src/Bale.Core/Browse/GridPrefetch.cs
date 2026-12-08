namespace Bale.Core.Browse;

/// <summary>
/// When a paged grid asks for its next page (behavior-spec §0/§11 "a prefetch depth"). The depth is in rows ahead of
/// the furthest of the focused and the last visible card. It grows with how fast focus moves down, so a held or
/// repeated Down reaches the end of the loaded rows only after the next page has had <see cref="LeadMilliseconds"/>
/// to arrive, and is capped at one page of rows (only one request runs at a time).
/// </summary>
public sealed class GridPrefetch
{
    // Xbox values (per platform, behavior-spec §11). A low-end platform picks a longer lead.
    /// <summary>Rows kept ahead even when focus rests: one screenful (two rows) plus two.</summary>
    public const int MinimumRows = 4;
    /// <summary>The time a next page gets before a moving focus would reach it: a remote server's page round trip
    /// (~0.5–1 s measured on the owner's setup) with headroom for the throttled CPU after idle.</summary>
    public const int LeadMilliseconds = 1500;
    /// <summary>A pause longer than this ends a run; the speed starts over.</summary>
    public const int RunGapMilliseconds = 1000;

    private int? _lastRow;
    private long _lastAt;

    /// <summary>Focus speed, rows per second (smoothed over the current run).</summary>
    public double RowsPerSecond { get; private set; }

    public void Reset()
    {
        _lastRow = null;
        RowsPerSecond = 0;
    }

    /// <summary>Records that focus is on <paramref name="row"/> at <paramref name="nowMs"/>.</summary>
    public void Focus(int row, long nowMs)
    {
        if (_lastRow is { } last && row != last)
        {
            var elapsed = nowMs - _lastAt;
            if (elapsed > RunGapMilliseconds || row < last) RowsPerSecond = 0;
            else
            {
                var rate = (row - last) * 1000.0 / Math.Max(50, elapsed);
                RowsPerSecond = RowsPerSecond <= 0 ? rate : (RowsPerSecond + rate) / 2;
            }
        }
        else if (_lastRow is null || nowMs - _lastAt > RunGapMilliseconds) RowsPerSecond = 0;
        _lastRow = row;
        _lastAt = nowMs;
    }

    /// <summary>Rows to keep loaded ahead, from the speed and the page size.</summary>
    public int DepthRows(int pageSize, int columns)
    {
        columns = Math.Max(1, columns);
        var pageRows = Math.Max(MinimumRows, (pageSize + columns - 1) / columns);
        var moving = (int)Math.Ceiling(RowsPerSecond * LeadMilliseconds / 1000.0);
        return Math.Clamp(moving, MinimumRows, pageRows);
    }

    /// <summary>True when the next page should be requested now. A request already running, no more pages or a
    /// paused (failed) paging never asks again, so requests stay one at a time.</summary>
    public bool ShouldRequest(int focusIndex, int lastVisibleIndex, int count, int columns, int pageSize,
        bool hasMore, bool loading)
    {
        if (!hasMore || loading || count <= 0) return false;
        columns = Math.Max(1, columns);
        var reached = Math.Max(focusIndex, lastVisibleIndex);
        if (reached < 0) return false;
        var lastRow = (count - 1) / columns;
        var rowsLeft = lastRow - Math.Min(reached, count - 1) / columns;
        return rowsLeft <= DepthRows(pageSize, columns);
    }

    /// <summary>The loading mark shows only when focus is on the last loaded row while the next page loads.</summary>
    public static bool FocusAtLoadedEnd(int focusIndex, int count, int columns) =>
        count > 0 && focusIndex >= 0 && focusIndex / Math.Max(1, columns) >= (count - 1) / Math.Max(1, columns);
}
