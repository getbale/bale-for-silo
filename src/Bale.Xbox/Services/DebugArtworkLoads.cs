#if DEBUG_SERVER
using System.Collections.Concurrent;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>Recent navigation scopes. Async work keeps the scope that started it across page changes.</summary>
internal sealed class DebugArtworkLoads(string page, int sequence)
{
    internal enum Counter
    {
        DiskHit, DiskMiss, JoinedDownload, HttpGet, HttpCache, Network, UnknownHttpSource,
        DecodeStart, DecodeComplete, XamlUri, KeptLogo,
    }

    private const int HistoryLimit = 8;
    private static readonly Queue<DebugArtworkLoads> History = new();
    private static readonly int CounterCount = Enum.GetValues<Counter>().Length;
    private static int _sequence;
    private static DebugArtworkLoads? _current;
    private readonly ConcurrentDictionary<(string Kind, string Row), int> _kinds = new();
    private readonly int[] _counts = new int[CounterCount];

    internal static DebugArtworkLoads? Current => Volatile.Read(ref _current);

    // Navigation and the debug endpoint run on the UI thread. Downloads only hold their own scope.
    internal static void Begin(string page)
    {
        var entry = new DebugArtworkLoads(page, ++_sequence);
        History.Enqueue(entry);
        if (History.Count > HistoryLimit) History.Dequeue();
        Volatile.Write(ref _current, entry);
    }

    internal void Count(Counter point) => Interlocked.Increment(ref _counts[(int)point]);

    internal void DecodeKind(string kind, string? row) =>
        _kinds.AddOrUpdate((kind, row is null ? "-" : DebugNavigationHistory.Identity(row)), 1, static (_, count) => count + 1);

    private int Read(Counter point) => Volatile.Read(ref _counts[(int)point]);

    internal static string Describe()
    {
        var output = new StringBuilder();
        foreach (var scope in History)
        {
            output.AppendLine($"load={scope.Sequence} page={scope.Page} disk-hit={scope.Read(Counter.DiskHit)} disk-miss={scope.Read(Counter.DiskMiss)}"
                + $" joined={scope.Read(Counter.JoinedDownload)} http-get={scope.Read(Counter.HttpGet)} http-cache={scope.Read(Counter.HttpCache)}"
                + $" network={scope.Read(Counter.Network)} http-unknown={scope.Read(Counter.UnknownHttpSource)}"
                + $" decode-start={scope.Read(Counter.DecodeStart)} decode-complete={scope.Read(Counter.DecodeComplete)}"
                + $" xaml-uri={scope.Read(Counter.XamlUri)} kept-logo={scope.Read(Counter.KeptLogo)}");
            foreach (var kind in scope._kinds.OrderBy(entry => entry.Key.Kind).ThenBy(entry => entry.Key.Row))
                output.AppendLine($"  kind={kind.Key.Kind} row={kind.Key.Row} decode-start={kind.Value}");
        }
        return output.Length > 0 ? output.ToString() : "artwork-loads: no page loads\n";
    }

    private string Page => page;
    private int Sequence => sequence;
}
#endif
