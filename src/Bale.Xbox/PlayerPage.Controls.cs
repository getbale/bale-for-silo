using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media;
using Windows.Media.Playback;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// Transport input (TvPlayerRemoteKeyAction.kt): Play/Pause, Stop and skips from the controller,
/// keyboard and media remote, whether they arrive as keys or through the system media controls.
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>App's key hook: true when the player acted on or swallowed the key.</summary>
    internal bool HandlePlayerKey(VirtualKey key, bool keyDown, bool firstDown)
    {
#if DEBUG_SERVER
        if (_enginePlayer is not null) return HandleEngineKey(key, keyDown, firstDown);
#endif
        if (!_active || _leaving || _face is not { } face) return false;
        return face.Key((int)key, keyDown, firstDown, ModifierHeld());
    }

    private static bool ModifierHeld()
    {
        var window = Window.Current?.CoreWindow;
        if (window is null) return false;
        return Down(VirtualKey.Control) || Down(VirtualKey.Menu) || Down(VirtualKey.LeftWindows) || Down(VirtualKey.RightWindows);
        bool Down(VirtualKey key) => (window.GetKeyState(key) & CoreVirtualKeyStates.Down) != 0;
    }

    private async Task RunPlaybackControlAsync(PlaybackControlRequest request, string route)
    {
        var (status, body) = await SetPlaybackAsync(request);
        if (!status.StartsWith("200", StringComparison.Ordinal))
            Log.Info($"player: transport {route} {request} not applied: {status} {body.Trim()}");
    }

    /// <summary>
    /// The system media controls (media remote, the Guide's media tile). MediaPlayer's command manager
    /// keeps owning them, so their status follows playback; Bale handles the commands so they take the
    /// same path as the keys: Play/Pause with state reporting, next/previous and fast-forward/rewind skip.
    /// </summary>
    private void AttachSystemControls(MediaPlayer player)
    {
        var commands = player.CommandManager;
        commands.IsEnabled = true;
        foreach (var behavior in new[] { commands.NextBehavior, commands.PreviousBehavior, commands.FastForwardBehavior, commands.RewindBehavior })
            behavior.EnablingRule = MediaCommandEnablingRule.Always;
        commands.PlayReceived += (_, args) => { args.Handled = true; SystemControl(player, PlaybackControlRequest.Play, null); };
        commands.PauseReceived += (_, args) => { args.Handled = true; SystemControl(player, PlaybackControlRequest.Pause, null); };
        commands.NextReceived += (_, args) => { args.Handled = true; SystemControl(player, null, true); };
        commands.FastForwardReceived += (_, args) => { args.Handled = true; SystemControl(player, null, true); };
        commands.PreviousReceived += (_, args) => { args.Handled = true; SystemControl(player, null, false); };
        commands.RewindReceived += (_, args) => { args.Handled = true; SystemControl(player, null, false); };
    }

    /// <summary>A system media command for <paramref name="source"/> (the mount's MediaPlayer or its backend).</summary>
    private void SystemControl(object source, PlaybackControlRequest? request, bool? skipForward) => _ = DispatchAsync(() =>
    {
        if (!_active || _leaving || _attempt?.Media is not { } media
            || !(ReferenceEquals(media.NativePlayer, source) || ReferenceEquals(media.Player, source))) return;
        if (request is { } control)
        {
            Log.Info("player: transport system=" + control);
            if (_face?.AcceptsSystemToggle(Environment.TickCount64) != false) _ = RunPlaybackControlAsync(control, "system");
        }
        else if (skipForward is { } forward)
        {
            Log.Info("player: transport system=" + (forward ? "forward" : "back"));
            _face?.Tell(forward ? PlayerNews.SystemSkipForward : PlayerNews.SystemSkipBack);
        }
    });
}
