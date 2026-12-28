using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>The pages that Rust draws, and whose calls it makes itself with this session's login.</summary>
internal sealed partial class BaleCoreApi
{
    /// <summary>The pages from now on read with this session. Rust keeps it as long as a page needs it.</summary>
    public void OpenForPages() => bale_app_window_session(_session);

    /// <summary>No server is open.</summary>
    public static void OpenNoneForPages() => bale_app_window_session(0);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_app_window_session(SessionHandle session);

    /// <param name="noSession">0.</param>
    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_app_window_session(nint noSession);

    /// <summary>What the viewer sees and presses over a film (<see cref="PlayerFace"/>).</summary>
    public unsafe int OpenPlayerFace(BaleCorePage title, byte[] start, PlayerFace.HostCalls* calls, ulong* player)
    {
        fixed (byte* json = start) return bale_player_open(_session, title, json, (nuint)start.Length, calls, player);
    }

    /// <summary>The same while nobody is signed in.</summary>
    public static unsafe int OpenPlayerFaceOfNobody(BaleCorePage title, byte[] start, PlayerFace.HostCalls* calls, ulong* player)
    {
        fixed (byte* json = start) return bale_player_open(0, title, json, (nuint)start.Length, calls, player);
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_player_open(SessionHandle session, BaleCorePage title, byte* json, nuint length,
        PlayerFace.HostCalls* calls, ulong* player);

    /// <param name="noSession">0.</param>
    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_player_open(nint noSession, BaleCorePage title, byte* json, nuint length,
        PlayerFace.HostCalls* calls, ulong* player);
}
