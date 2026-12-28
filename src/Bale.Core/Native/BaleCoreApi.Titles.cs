using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Core.Native;

/// <summary>What the session remembers of its titles, asked without a call (native/bale-core/src/abi_api/titles.rs).</summary>
internal sealed partial class BaleCoreApi
{
    /// <param name="id">Null for every title.</param>
    public unsafe void ForgetTitle(string? id)
    {
        if (_session.IsClosed) return;
        var text = id is null ? null : Encoding.UTF8.GetBytes(id);
        // An empty id is no null: it names no title.
        fixed (byte* data = text is { Length: 0 } ? [0] : text) bale_core_titles_forget(_session, data, (nuint)(text?.Length ?? 0));
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe void bale_core_titles_forget(SessionHandle session, byte* id, nuint length);
}
