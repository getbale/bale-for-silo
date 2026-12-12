#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>
/// bale_core.dll's shell top bar model (native/bale-core/src/shell_model.rs, abi_shell.rs): keys, focus, the open menu
/// and the dwell. The caller acts on the returned actions. UI thread only.
/// </summary>
internal sealed unsafe partial class RustShellModel : IDisposable
{
    private const string Library = "bale_core";

    [StructLayout(LayoutKind.Sequential)]
    internal struct Action
    {
        public int Kind;
        public int Menu;
        public int X;
        public int Y;
        public int Z;

        public override readonly string ToString() => Kind switch
        {
            1 => $"open {MenuName(Menu)} at {(X < 0 ? "avatar" : $"tab{X}")}{(Y != 0 ? " entered" : string.Empty)}",
            2 => "close",
            3 => "focus " + FocusName(X, Y, Z),
            4 => $"navigate tab{X}",
            5 => $"activate {MenuName(Menu)} column{X} row{Y}",
            _ => "none",
        };
    }

    internal enum Key { Left, Right, Up, Down, Select, Back, Menu }

    internal static string MenuName(int menu) => menu switch { 0 => "library", 1 => "for-you", 2 => "profile", _ => "none" };

    internal static string FocusName(int kind, int index, int row) => kind switch
    {
        0 => "page",
        1 => $"tab{index}",
        2 => "avatar",
        3 => $"row column{index} row{row}",
        _ => "none",
    };

    [DllImport(Library, ExactSpelling = true)] private static extern nint bale_core_shell_create(byte* kinds, int count);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_core_shell_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_core_shell_set_tabs(nint handle, byte* kinds, int count);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_core_shell_set_rows(nint handle, int first, int second, int entry);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_shell_enter(nint handle, int anchor, byte quiet, ulong now, Action* output, int capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_shell_key(nint handle, int key, ulong now, Action* output, int capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_shell_tick(nint handle, ulong now, Action* output, int capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern long bale_core_shell_deadline(nint handle);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_core_shell_release(nint handle, byte leave);
    [DllImport(Library, ExactSpelling = true)] private static extern byte bale_core_shell_state(nint handle, Action* focus, Action* open);

    private const int Capacity = 8;
    private nint _handle;
    private byte[] _tabs;

    internal RustShellModel(byte[] tabs)
    {
        _tabs = tabs;
        fixed (byte* kinds = tabs) _handle = bale_core_shell_create(kinds, tabs.Length);
    }

    private static ulong Now => (ulong)Environment.TickCount64;

    internal void SetTabs(byte[] tabs)
    {
        if (tabs.AsSpan().SequenceEqual(_tabs)) return;
        _tabs = tabs;
        fixed (byte* kinds = tabs) bale_core_shell_set_tabs(_handle, kinds, tabs.Length);
    }

    internal void SetRows(int first, int second, int entry) => bale_core_shell_set_rows(_handle, first, second, entry);

    private static Action[] Read(Action* buffer, int count) => new ReadOnlySpan<Action>(buffer, Math.Clamp(count, 0, Capacity)).ToArray();

    internal Action[] Enter(int anchor, bool quiet)
    {
        var buffer = stackalloc Action[Capacity];
        return Read(buffer, bale_core_shell_enter(_handle, anchor, quiet ? (byte)1 : (byte)0, Now, buffer, Capacity));
    }

    internal Action[] Press(Key key)
    {
        var buffer = stackalloc Action[Capacity];
        return Read(buffer, bale_core_shell_key(_handle, (int)key, Now, buffer, Capacity));
    }

    internal Action[] Tick()
    {
        var buffer = stackalloc Action[Capacity];
        return Read(buffer, bale_core_shell_tick(_handle, Now, buffer, Capacity));
    }

    /// <summary>Milliseconds until the pending dwell ends, or null.</summary>
    internal long? DwellIn
    {
        get
        {
            var at = bale_core_shell_deadline(_handle);
            return at < 0 ? null : Math.Max(0, at - (long)Now);
        }
    }

    /// <summary>Focus left the bar by the host's doing (true), or the host closed the menu itself (false).</summary>
    internal void Release(bool leave) => bale_core_shell_release(_handle, leave ? (byte)1 : (byte)0);

    /// <summary>The focus (Kind −1 before any) and the open menu (Menu −2 when none).</summary>
    internal (Action Focus, Action Open) State
    {
        get
        {
            Action focus, open;
            if (bale_core_shell_state(_handle, &focus, &open) == 0) return (new Action { X = -1 }, new Action { Menu = -2 });
            return (focus, open);
        }
    }

    public void Dispose()
    {
        if (_handle == 0) return;
        bale_core_shell_destroy(_handle);
        _handle = 0;
    }
}
#endif
