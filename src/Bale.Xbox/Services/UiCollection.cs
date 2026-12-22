using System.Reflection;
using Windows.UI.Xaml;

namespace Bale.Xbox.Services;

/// <summary>
/// Keeps full garbage collections out of the menus' animations. CsWinRT calls GC.AddMemoryPressure(1000) for every
/// managed wrapper of a UI object, and .NET runs a full collection for each 4 MB or so of it: about 5,000 wrappers,
/// two presses of the d-pad on Home. With the UI's object graph to trace, each one pauses the app for about 30 ms.
/// The limit is raised here, and a collection runs once the viewer stops pressing buttons instead.
/// </summary>
internal static class UiCollection
{
    // Extra pressure allowed before .NET's own limit (4 MB) counts: about 130,000 wrappers in all.
    private const long Allowance = 124 * 1024 * 1024;
    private const long IdleAllocation = 8 * 1024 * 1024;
    private static readonly DispatcherTimer Idle = new() { Interval = TimeSpan.FromSeconds(1.5) };
    private static long[]? _added;
    private static long _allocated;

    internal static void Start()
    {
        try
        {
            // System.GC's running totals of added pressure, one per recent full collection. .NET has no setting for this.
            _added = typeof(GC).GetField("s_addPressure", BindingFlags.NonPublic | BindingFlags.Static)?.GetValue(null) as long[];
        }
        catch (Exception ex)
        {
            Log.Error("UI collection", ex);
        }
        Log.Info($"UI collection: limit raised={_added is not null}");
        Idle.Tick += (_, _) => CollectWhenIdle();
        if (_added is null) return;
        Allow();
        _ = new FullCollectionWatch();
    }

    /// <summary>When a button was last pressed (<see cref="Environment.TickCount64"/>); 0 before the first press.</summary>
    internal static long LastInput { get; private set; }

    /// <summary>A button was pressed: the next collection waits until they stop.</summary>
    internal static void NoteInput()
    {
        LastInput = Environment.TickCount64;
        Idle.Stop();
        Idle.Start();
    }

    private static void CollectWhenIdle()
    {
        Idle.Stop();
        // The player manages its own collections (PlaybackGcLatency, PlaybackMemoryRelease).
        if (Window.Current?.Content is not PageFrame { Content: not PlayerPage }) return;
        var allocated = GC.GetTotalAllocatedBytes(precise: false);
        if (allocated - _allocated < IdleAllocation) return;
        _allocated = allocated;
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: false);
    }

    private static void Allow()
    {
        if (_added is not { } added) return;
        for (var i = 0; i < added.Length; i++) Interlocked.Exchange(ref added[i], -Allowance);
    }

    /// <summary>Finalized at each full collection, which starts one of the totals again at zero.</summary>
    private sealed class FullCollectionWatch
    {
        ~FullCollectionWatch()
        {
            if (Environment.HasShutdownStarted) return;
            Allow();
            GC.ReRegisterForFinalize(this);
        }
    }
}
