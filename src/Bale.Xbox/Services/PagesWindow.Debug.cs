#if DEBUG_SERVER
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>What the debug server asks of the window.</summary>
internal static partial class PagesWindow
{
    /// <summary>What comes into the player's place is <see cref="RustHomePage"/>.</summary>
    private static bool _debugComesHome;

    /// <summary>`rust-home open`.</summary>
    internal static void DebugOpenRustHome()
    {
        _debugComesHome = true;
        Tell(WindowEvent.DebugPlayer());
    }

    /// <summary>`rust-home close`.</summary>
    internal static void DebugCloseRustHome() => Tell(WindowEvent.PlayerLeft());
}
#endif
