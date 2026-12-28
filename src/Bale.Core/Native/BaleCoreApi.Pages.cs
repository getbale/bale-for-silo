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
}
