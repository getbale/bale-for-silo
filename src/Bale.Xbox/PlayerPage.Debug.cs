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
}
#endif
