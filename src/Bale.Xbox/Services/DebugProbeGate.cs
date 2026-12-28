#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>One probe at a time, those of the debug server in Rust included, which keeps the gate (native/bale-app/src/debug_server/probe_gate.rs).</summary>
internal static class DebugProbeGate
{
    /// <summary>False: a probe runs already.</summary>
    internal static bool TryBegin() => bale_debug_server_probe(0) != 0;

    internal static void End() => bale_debug_server_probe(1);

    /// <summary><c>mem-pressure</c> holds memory, which every reading of it would show.</summary>
    internal static bool HoldsPressure => bale_debug_server_probe(2) != 0;

    [DllImport("bale_native", ExactSpelling = true)]
    private static extern uint bale_debug_server_probe(uint what);
}
#endif
