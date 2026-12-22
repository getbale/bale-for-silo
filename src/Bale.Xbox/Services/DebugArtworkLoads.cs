#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>Native picture-cache measurements bounded by page navigation.</summary>
internal static class DebugArtworkLoads
{
    private readonly record struct Counters(long Clock, long Found, long NotFound, long Joined);
    private readonly record struct Scope(string Page, int Sequence, Counters Start);
    private static readonly Queue<Scope> History = new();
    private static int _sequence;

    // Navigation and the debug endpoint run on the UI thread.
    internal static void Begin(string page)
    {
        using var stats = Read();
        var start = stats is null ? default : Count(stats.RootElement);
        History.Enqueue(new(page, ++_sequence, start));
        if (History.Count > 8) History.Dequeue();
    }

    internal static string Clear()
    {
        BaleCorePictures.Clear();
        History.Clear();
        return "artwork-loads: cache cleared\n";
    }

    internal static string Describe()
    {
        using var stats = Read();
        if (stats is null || History.Count == 0) return "artwork-loads: no page loads\n";
        var root = stats.RootElement;
        var downloads = root.GetProperty("downloads").EnumerateArray().ToArray();
        var scopes = History.ToArray();
        var output = new StringBuilder();
        for (var i = 0; i < scopes.Length; i++)
        {
            var scope = scopes[i];
            var end = i + 1 < scopes.Length ? scopes[i + 1].Start : Count(root);
            var first = long.MaxValue;
            var last = 0L;
            var failed = 0;
            var bytes = 0L;
            var times = new List<long>();
            foreach (var download in downloads)
            {
                var start = Number(download, "start_ms");
                if (start < scope.Start.Clock || (i + 1 < scopes.Length && start >= end.Clock)) continue;
                var finish = Number(download, "end_ms");
                first = Math.Min(first, start);
                last = Math.Max(last, finish);
                if (!download.GetProperty("ok").GetBoolean()) failed++;
                bytes += Number(download, "bytes");
                times.Add(finish - start);
            }
            times.Sort();
            var median = times.Count == 0 ? 0 : (times[times.Count / 2] + times[(times.Count - 1) / 2]) / 2.0;
            var elapsed = times.Count == 0 ? 0 : last - first;
            output.AppendLine(FormattableString.Invariant(
                $"load={scope.Sequence} page={scope.Page} found={end.Found - scope.Start.Found} not-found={end.NotFound - scope.Start.NotFound} joined={end.Joined - scope.Start.Joined} downloads={times.Count} failed={failed} KB={bytes / 1024.0:F1} elapsed-ms={elapsed} median-ms={median:F1}"));
        }
        return output.ToString();
    }

    private static JsonDocument? Read() => BaleCorePictures.Stats() is { } bytes ? JsonDocument.Parse(bytes) : null;

    private static Counters Count(JsonElement root) =>
        new(Number(root, "now_ms"), Number(root, "found"), Number(root, "not_found"), Number(root, "joined"));

    private static long Number(JsonElement element, string key) => element.GetProperty(key).GetInt64();
}
#endif
