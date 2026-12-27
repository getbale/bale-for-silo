#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>ShellPage instances and those of the landings (Home, Recommended, For You) count as pages too, and also on their own (the shell-cache experiment).</summary>
internal enum DebugUiObjectKind { Page, DetailPage, DetailModel, Resource, Card, Row, Bitmap, ShellPage, LandingPage }

/// <summary>Totals since launch for the `mem` "UI activity" line; names in <see cref="DebugUiMemoryState.CounterNames"/>.</summary>
internal enum DebugUiCounter
{
    ShellReturn, HomeRead, HomeApply, RowUpdate, CardUpdate, CardNotify, CardArtNew, CardArtResigned,
    WatchStart, WatchStop, BitmapFill, BitmapRelease, BackdropShow, BackdropResigned, SurfaceCreated, SurfaceDisposed,
    ArtGraphCreated, ArtGraphDisposed, WashCreated, WashDisposed, TintSample, ShadowCreated, ShadowDisposed,
    ResidencyScan, RailAttach, ShellUncached, ShellRestored, ShellRetired, HomeSeeded, HomeTreeDetached, HomeTreeRebuilt,
    PlaybackBrowseDetached, PlaybackBrowseRebuilt, PlaybackDetailDetached, PlaybackDetailRebuilt, HeroLayerReuse, HeroLayerRebuild,
}

/// <summary>Weak managed-wrapper counts, safe to read after GC from the debug worker. No XAML or reflection.</summary>
internal sealed class DebugUiMemoryState
{
    /// <summary>One per <see cref="DebugUiCounter"/>, in order (DebugUiMemoryTests checks the pairing).</summary>
    internal static readonly string[] CounterNames =
    [
        "shell-return", "home-read", "home-apply", "row-update", "card-update", "card-notify", "card-art-new", "card-art-resigned",
        "watch-start", "watch-stop", "bitmap-fill", "bitmap-release", "backdrop-show", "backdrop-resigned", "surface-created", "surface-disposed",
        "art-graph-created", "art-graph-disposed", "wash-created", "wash-disposed", "tint-sample", "shadow-created", "shadow-disposed",
        "residency-scan", "rail-attach", "shell-uncached", "shell-restored", "shell-retired", "home-seeded", "home-tree-detached",
        "home-tree-rebuilt", "playback-browse-detached", "playback-browse-rebuilt", "playback-detail-detached", "playback-detail-rebuilt",
        "hero-layer-reuse", "hero-layer-rebuild",
    ];

    private readonly object _gate = new();
    private readonly List<(WeakReference<object> Target, DebugUiObjectKind Kind, UiResourceCounts Registered)> _objects = new();
    private int _detailCreated;
    private readonly int[] _activity = new int[CounterNames.Length];
    private readonly int[] _created = new int[(int)DebugUiObjectKind.LandingPage + 1]; // one per kind, LandingPage last

    /// <summary>Any thread; a counter is a running total, so compare two `mem` readings.</summary>
    internal void Count(DebugUiCounter counter) => Interlocked.Increment(ref _activity[(int)counter]);

    internal string DescribeActivity() =>
        string.Join(" ", CounterNames.Select((name, index) => $"{name}={Volatile.Read(ref _activity[index])}"));

    internal void Track(object target, DebugUiObjectKind kind, UiResourceCounts registered = default)
    {
        lock (_gate)
        {
            // A cached page can pass through PageFrame many times; count its identity once.
            if (IsPage(kind)
                && _objects.Any(entry => entry.Target.TryGetTarget(out var old) && ReferenceEquals(old, target))) return;
            _objects.Add((new(target), kind, registered));
            _created[(int)kind]++;
            if (kind == DebugUiObjectKind.DetailPage) _detailCreated++;
            if (_objects.Count % 128 == 0) Prune();
        }
    }

    internal string Describe()
    {
        lock (_gate)
        {
            Prune();
            var pages = 0;
            var details = 0;
            var models = 0;
            var cards = 0;
            var rows = 0;
            var bitmaps = 0;
            var shells = 0;
            var landings = 0;
            UiResourceCounts registered = default;
            foreach (var entry in _objects)
            {
                if (!entry.Target.TryGetTarget(out _)) continue;
                switch (entry.Kind)
                {
                    case DebugUiObjectKind.Page: pages++; break;
                    case DebugUiObjectKind.DetailPage: pages++; details++; break;
                    case DebugUiObjectKind.DetailModel: models++; break;
                    case DebugUiObjectKind.Resource: registered += entry.Registered; break;
                    case DebugUiObjectKind.Card: cards++; break;
                    case DebugUiObjectKind.Row: rows++; break;
                    case DebugUiObjectKind.Bitmap: bitmaps++; break;
                    case DebugUiObjectKind.ShellPage: pages++; shells++; break;
                    case DebugUiObjectKind.LandingPage: pages++; landings++; break;
                }
            }
            return $"live pages={pages} Detail={details} Detail models={models} Detail created={_detailCreated}; registered recipes {registered}"
                + $"; cards={cards}/{_created[(int)DebugUiObjectKind.Card]} rows={rows}/{_created[(int)DebugUiObjectKind.Row]}"
                + $" bitmaps={bitmaps}/{_created[(int)DebugUiObjectKind.Bitmap]}"
                + $" shells={shells}/{_created[(int)DebugUiObjectKind.ShellPage]} landings={landings}/{_created[(int)DebugUiObjectKind.LandingPage]} (alive/created)";
        }
    }

    private static bool IsPage(DebugUiObjectKind kind) =>
        kind is DebugUiObjectKind.Page or DebugUiObjectKind.DetailPage or DebugUiObjectKind.ShellPage or DebugUiObjectKind.LandingPage;

    private void Prune() => _objects.RemoveAll(entry => !entry.Target.TryGetTarget(out _));
}

internal static class DebugUiMemory
{
    internal static readonly DebugUiMemoryState State = new();
}
#endif
