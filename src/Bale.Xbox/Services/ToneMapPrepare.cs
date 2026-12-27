using System.Diagnostics;
using System.Runtime.InteropServices;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// Compiles the shaders of the tone map's compute pass while Home rests, on a thread of its own: 0.2 to 0.8 s each on
/// a Series X (2026-12-24), which the first film that needs one would otherwise wait for before its first picture.
/// The driver keeps them until the app ends. Every build, once per process, never while a playback runs: a film that
/// starts in between stops it after the shader it is at, and the next resting Home goes on from there.
/// </summary>
internal static class ToneMapPrepare
{
    /// <summary>
    /// Compiles shader number <c>step</c> of those this display's films can need: 0 = done, 1 = there are no more,
    /// negative = failed, which costs nothing but the time saved (native/bale-gpu/src/tonemap/prepare.rs).
    /// </summary>
    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern int bale_tonemap_prepare(uint displayWidth, uint sdrDisplay, uint step);

    private const int Idle = 0, Running = 1, Done = 2;
    private static int _state;
    // Only the thread that set Running touches it.
    private static uint _step;

    /// <summary>A resting Home has something to do here: it isn't done, and the wrapper lets the compute pass draw.</summary>
    internal static bool Wanted =>
        Volatile.Read(ref _state) == Idle && ConsoleToneMapPolicy.ComputePassWrapperSupported(FfmpegWrapperVersion.Value);

    /// <summary>Home rests (RustAppPage.Rest.cs; UI thread, where the display's facts are read). Returns at once.</summary>
    internal static void ForHome()
    {
        if (!Wanted || !ConsoleToneMapRuntime.IsAvailable || PlaybackResources.Lifetime.Active) return;
        if (Interlocked.CompareExchange(ref _state, Running, Idle) != Idle) return;
        var display = DisplayHdrOutput.CurrentFacts() ?? (Width: 0, Height: 0, SdrDisplay: true);
        new Thread(() => Run((uint)Math.Max(display.Width, 0), display.SdrDisplay))
        {
            IsBackground = true,
            Name = "bale-tone-map-prepare",
            Priority = ThreadPriority.BelowNormal,
        }.Start();
    }

    private static void Run(uint displayWidth, bool sdrDisplay)
    {
        var watch = Stopwatch.StartNew();
        var first = _step;
        int result;
        while ((result = bale_tonemap_prepare(displayWidth, sdrDisplay ? 1u : 0u, _step)) == 0)
        {
            _step++;
            if (PlaybackResources.Lifetime.Active) break;
        }
        var end = result == 0 ? "a playback started" : result > 0 ? "all done" : $"failed 0x{unchecked((uint)result):X8}";
        Log.Info($"player: compiled {_step - first} tone map shaders in {watch.ElapsedMilliseconds} ms ({end})");
        Volatile.Write(ref _state, result == 0 ? Idle : Done);
    }
}
