using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>The pages that Rust draws, and whose calls it makes itself with this session's login.</summary>
internal sealed partial class BaleCoreApi
{
    /// <param name="start"><see cref="AppPage.GridStart"/> or another page's.</param>
    public unsafe AppPage CreatePage(byte[] start)
    {
        ulong page;
        int status;
        fixed (byte* json = start) status = bale_app_create(_session, json, (nuint)start.Length, out page);
        return Made(status, page);
    }

    /// <summary>Makes a page for nobody yet: before a sign-in, and about the accounts themselves.</summary>
    public static unsafe AppPage CreatePageOfNobody(byte[] start)
    {
        ulong page;
        int status;
        fixed (byte* json = start) status = bale_app_create(0, json, (nuint)start.Length, out page);
        return Made(status, page);
    }

    private static AppPage Made(int status, ulong page) =>
        status == 0 ? new AppPage(page) : throw new BaleCoreException($"There is no page (0x{unchecked((uint)status):X8}).");

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_create(SessionHandle session, byte* json, nuint length, out ulong page);

    /// <param name="noSession">0.</param>
    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_create(nint noSession, byte* json, nuint length, out ulong page);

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
