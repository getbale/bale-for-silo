#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>What the debug server does with the drawn controls (player/debug_abi.rs's <c>bale_player_debug_do</c>).</summary>
public enum PlayerDebugAction : uint { TogglePane = 0, ScrollPane = 1 }

/// <summary>What the debug server and the test build's pane of figures do to it (native/bale-native/src/player/debug_abi.rs).</summary>
public sealed unsafe partial class PlayerHost
{
    /// <returns>Of <see cref="PlayerDebugAction.TogglePane"/>: the pane is up now.</returns>
    public bool DebugDo(PlayerDebugAction action, double value = 0) => bale_player_debug_do(Id, (uint)action, value) == Yes;

    /// <summary>The debug server's switches, from inside the question for them.</summary>
    public void DebugSet(byte[] settings)
    {
        fixed (byte* json = settings) Marshal.ThrowExceptionForHR(bale_player_debug_settings(Id, json, (nuint)settings.Length));
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_do(ulong player, uint action, double value);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_settings(ulong player, byte* json, nuint length);
}

#endif
