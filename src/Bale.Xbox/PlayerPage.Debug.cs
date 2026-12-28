#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core.Native;
using Bale.Xbox.Services;
using Windows.System;

namespace Bale.Xbox;

/// <summary>What the debug server asks of the player, and what the player asks only in a debug build.</summary>
public sealed partial class PlayerPage
{
    private int DebugCarry(ulong number, string what, JsonElement ask)
    {
        switch (what)
        {
            case "probe_file": _ = ProbeFileAsync(number, Film(ask)); break;
            case "debug_settings": _player!.DebugSet(DebugPlayerSettings.Read()); break;
        }
        return Done;
    }

    // ---- The pane of figures, which Rust fills

    internal bool DebugStatsVisible { get; private set; }

    internal void ToggleDebugStats() => DebugStatsVisible = _player?.DebugDo(PlayerDebugAction.TogglePane) == true;

    /// <summary>Right stick (keyboard U/N) scrolls the stats pane while it's open; true when handled.</summary>
    internal bool ScrollDebugStats(VirtualKey key)
    {
        if (!DebugStatsVisible) return false;
        double? step = key switch
        {
            VirtualKey.GamepadRightThumbstickUp or VirtualKey.U => -60,
            VirtualKey.GamepadRightThumbstickDown or VirtualKey.N => 60,
            _ => null,
        };
        if (step is not { } delta) return false;
        _player?.DebugDo(PlayerDebugAction.ScrollPane, delta);
        return true;
    }

    // ---- A file without a server

    /// <summary>Looks into the file through the film's own reader, before the film opens on it.</summary>
    private async Task ProbeFileAsync(ulong number, ulong film)
    {
        try
        {
            var probe = await Task.Run(() =>
            {
                using var bytes = DebugFilm.OpenFile(film);
                return DebugFileProbeReader.Read(bytes, CancellationToken.None);
            });
            _player?.DebugProbed(number, probe.Facts());
        }
        catch (DebugPlayUrlException ex) { _player?.DebugRefused(number, ex.Message); }
        // The player logs it.
        catch (Exception ex) { _player?.Answer(number, PlayerAnswer.Failed(ex.HResult)); }
    }
}
#endif
