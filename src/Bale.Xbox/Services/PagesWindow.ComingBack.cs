using System.Runtime.InteropServices;
using Bale.Core.Native;
using Bale.Core.Playback;
using Windows.ApplicationModel;
using Windows.UI.Core;
using Windows.UI.Xaml;

namespace Bale.Xbox.Services;

/// <summary>
/// Leaving Bale and coming back. What is due, and in which order, is Rust's (native/bale-app/src/coming_back.rs): this tells it what
/// the system says and does what only the host can. UI thread, but for <see cref="OnResuming"/> and <see cref="IsAway"/>.
/// </summary>
internal static partial class PagesWindow
{
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_app_window_system(byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_is_away();

    /// <summary>What tells the system that it needn't wait any longer, for each time that it does.</summary>
    private static readonly Dictionary<ulong, Action> Leaves = [];
    private static ulong _lastLeave;

    /// <summary>Another app is in front, or Bale is suspended. Any thread.</summary>
    internal static bool IsAway => bale_app_window_is_away() != 0;

    internal static void OnEnteredBackground(EnteredBackgroundEventArgs args) =>
        Leave(args.GetDeferral().Complete, SystemEvent.EnteredBackground);

    internal static void OnSuspending(SuspendingOperation operation) =>
        Leave(operation.GetDeferral().Complete, leave => SystemEvent.Suspending(leave, operation.Deadline - DateTimeOffset.UtcNow));

    /// <summary>May come from another thread, and before the app is on screen.</summary>
    internal static async void OnResuming()
    {
        if (_root is not { } root) return;
        try { await root.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () => TellSystem(SystemEvent.Resuming(Window.Current?.Visible == true))); }
        catch (Exception ex) { LogLeaving("resuming", ex); }
    }

    internal static void OnLeftBackground() => TellSystem(SystemEvent.LeftBackground());

    internal static void OnVisible(bool isVisible) => TellSystem(SystemEvent.Visible(isVisible));

    private static void Leave(Action complete, Func<ulong, byte[]> happened)
    {
        var leave = ++_lastLeave;
        Leaves.Add(leave, complete);
        if (!TellSystem(happened(leave))) EndLeave(leave);
    }

    /// <summary>False: there is no window, and nothing comes of it.</summary>
    private static unsafe bool TellSystem(byte[] said)
    {
        try
        {
            fixed (byte* json = said) return bale_app_window_system(json, (nuint)said.Length) != 0;
        }
        catch (Exception ex)
        {
            // A missing DLL: the system must not wait for it.
            LogLeaving("no window", ex);
            return false;
        }
    }

    // ---- What Rust asks for

    private static void EndLeave(ulong leave)
    {
        if (Leaves.Remove(leave, out var complete)) complete();
    }

    /// <summary>Its closing waits for the UI thread, on which the system says "suspending": nothing may wait for it here.</summary>
    private static async void ClosePlayer(ulong leave)
    {
        try { if (Player is { } player) await player.SuspendPlaybackAsync(); }
        catch (Exception ex) { LogLeaving("the player", ex); }
        if (!TellSystem(SystemEvent.PlayerClosed(leave))) EndLeave(leave);
    }

    private static async void Collect(ulong leave, TimeSpan wait)
    {
        try
        {
            _ = PlaybackMemoryRelease.Shared.Schedule();
            await PlaybackMemoryRelease.Shared.WaitAsync(wait);
        }
        catch (Exception ex) { LogLeaving("collection", ex); }
        if (!TellSystem(SystemEvent.Collected(leave))) EndLeave(leave);
    }

    private static async void PlayerGoesBack()
    {
        try { if (Player is { } player) await player.RestoreAfterBackgroundAsync(); }
        catch (Exception ex) { LogLeaving("the player's return", ex); }
    }

    private static void LogLeaving(string what, Exception ex) =>
        Log.Info($"leaving or coming back: {what} type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
}
