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
    /// A command of the system media controls (media remote, the Guide's media tile) for the film that plays. It takes the
    /// same path as the keys: Play/Pause with state reporting, next/previous and fast-forward/rewind skip.
    /// </summary>
    private void SystemControl(FilmButton button)
    {
        if (!_active || _leaving) return;
        PlaybackControlRequest? request = button switch
        {
            FilmButton.Play => PlaybackControlRequest.Play,
            FilmButton.Pause => PlaybackControlRequest.Pause,
            _ => null,
        };
        if (request is { } control)
        {
            Log.Info("player: transport system=" + control);
            if (_face?.AcceptsSystemToggle(Environment.TickCount64) != false) _ = RunPlaybackControlAsync(control, "system");
        }
        else
        {
            var forward = button == FilmButton.Forward;
            Log.Info("player: transport system=" + (forward ? "forward" : "back"));
            _face?.Tell(forward ? PlayerNews.SystemSkipForward : PlayerNews.SystemSkipBack);
        }
    }
}
