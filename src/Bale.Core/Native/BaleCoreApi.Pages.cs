using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>What Rust draws over a film, whose calls it makes itself with this session's login.</summary>
internal sealed partial class BaleCoreApi
{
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
