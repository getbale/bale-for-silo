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

    /// <summary>A number that is another one after every change the viewer made.</summary>
    /// <param name="note">Something has just played: a change too.</param>
    public ulong TitleChanges(bool note = false) => _session.IsClosed ? 0 : bale_core_titles_changes(_session, note ? 1 : 0);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe void bale_core_titles_forget(SessionHandle session, byte* id, nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern ulong bale_core_titles_changes(SessionHandle session, int note);
}
