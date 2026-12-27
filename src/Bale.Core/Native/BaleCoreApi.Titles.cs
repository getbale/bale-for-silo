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

    /// <summary>Something has just played: the pages that show a title may show something old now.</summary>
    public void NoteTitleChange()
    {
        if (!_session.IsClosed) bale_core_titles_note_change(_session);
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe void bale_core_titles_forget(SessionHandle session, byte* id, nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_titles_note_change(SessionHandle session);
}
