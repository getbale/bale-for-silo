using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>The account's profiles, as the pages in Rust share them (native/bale-core/src/household.rs).</summary>
internal sealed partial class BaleCoreApi
{
    /// <summary>
    /// Another account comes, or nobody is signed in any more: its profiles are not known, and nobody manages them until the
    /// primary's PIN is given again.
    /// </summary>
    public void ForgetHousehold()
    {
        if (!_session.IsClosed) bale_core_household_forget(_session);
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_household_forget(SessionHandle session);
}
