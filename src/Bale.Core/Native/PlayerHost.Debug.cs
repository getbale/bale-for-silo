#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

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

    /// <summary>What the file is that plays without a server.</summary>
    public void DebugProbed(ulong number, byte[] facts)
    {
        fixed (byte* json = facts) Marshal.ThrowExceptionForHR(bale_player_debug_probed(Id, number, json, (nuint)facts.Length));
    }

    /// <param name="reason">One of Bale's own texts, never one of an exception.</param>
    public void DebugRefused(ulong number, string reason)
    {
        var words = Encoding.UTF8.GetBytes(reason);
        fixed (byte* text = words) bale_player_debug_refused(Id, number, text, (nuint)words.Length);
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_do(ulong player, uint action, double value);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_settings(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_probed(ulong player, ulong number, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_refused(ulong player, ulong number, byte* reason, nuint length);
}

#endif
