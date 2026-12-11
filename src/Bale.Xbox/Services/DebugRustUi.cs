#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// bale_ui.dll (native/bale-ui-ffi): a page drawn in Rust inside a XAML element, for the debug commands `rust-home` and
/// `rust-grid`.
/// UI thread only, except the DLL's own threads. A handle is a number the DLL checks, so a late or second call is safe.
/// </summary>
internal sealed unsafe partial class DebugRustUi : IDisposable
{
    private const uint ExpectedAbi = 4;
    private const string Library = "bale_ui.dll";

    /// <summary>What became of a key (the DLL's Reply).</summary>
    internal enum KeyReply { NotHandled = 0, Handled = 1, LeaveUp = 2, LeaveBack = 3 }

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_key(ulong handle, int key, int isDown, int isRepeat);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_focus(ulong handle, int focused);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_suspend(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resume(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_stats(ulong handle, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_close(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, byte* title, nuint titleLength, int cardKind, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_items(ulong handle, byte* json, nuint jsonLength, int append);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_state(ulong handle, int state, byte* heading, nuint headingLength, byte* hint, nuint hintLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_more(ulong handle, int more);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_focus_item(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_header(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_focus_control(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_action(ulong handle, byte* label, nuint labelLength);

    /// <summary>A grid page's event (the DLL's event kinds 1 to 6), on the UI thread.</summary>
    internal enum GridEventKind { Activate = 1, WantPictures = 2, Focus = 3, NearEnd = 4, Retry = 5, RetryMore = 6, Control = 7, ControlFocus = 8, Action = 9, Letter = 10 }

    /// <summary>What the grid shows (bale_ui_grid_set_state).</summary>
    internal enum GridState { Content = 0, Loading = 1, Empty = 2, Error = 3 }

    /// <summary>The next page's state (bale_ui_grid_set_more).</summary>
    internal enum GridMore { Idle = 0, Loading = 1, Failed = 2 }

    private ulong _handle;
    private Action<GridEventKind, int, int, string>? _events;

    private DebugRustUi(ulong handle) => _handle = handle;

    /// <summary>The page that is open, if any: there is one at a time.</summary>
    internal static DebugRustUi? Current { get; private set; }

    /// <summary>False once closed, also when a newer page took the DLL's one page (OpenPage).</summary>
    internal bool IsOpen => _handle != 0;

    /// <summary>Opens the Home page in <paramref name="container"/>; null (and logged) when it can't.</summary>
    internal static DebugRustUi? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale) => OpenPage(compositor, container, width, height, scale, null, null);

    /// <summary>
    /// Opens a grid page titled <paramref name="title"/> (in its skeleton); <paramref name="events"/> gets its events on
    /// the UI thread, never inside a call to the DLL. Null (and logged) when it can't.
    /// </summary>
    internal static DebugRustUi? OpenGrid(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, string title, Action<GridEventKind, int, int, string> events) =>
        OpenPage(compositor, container, width, height, scale, title, events);

    private static DebugRustUi? OpenPage(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, string? title, Action<GridEventKind, int, int, string>? events)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi)
            {
                Log.Info($"Rust UI: bale_ui ABI {abi}, expected {ExpectedAbi}");
                return null;
            }
            // bale_ui.dll holds one page per thread and refuses a second: a page pushed over another (a Collection
            // from the Collections list) opens before the old page's Unloaded. The newest page wins; the old one
            // sees IsOpen false and opens again when it is shown again.
            Current?.Dispose();
            // References for this call only: Rust adds its own for what it keeps.
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            if (title is null)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            }
            else
            {
                var name = Encoding.UTF8.GetBytes(title);
                fixed (byte* path = assets)
                fixed (byte* text = name)
                    hr = bale_ui_grid_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        text, (nuint)name.Length, 0, &OnGridEvent, &handle);
            }
            if (hr < 0)
            {
                Log.Info($"Rust UI: open failed 0x{unchecked((uint)hr):X8}");
                return null;
            }
            return Current = new DebugRustUi(handle) { _events = events };
        }
        catch (Exception ex)
        {
            // Includes a missing DLL: not every debug build packages it.
            Log.Info($"Rust UI: open failed ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
            return null;
        }
        finally
        {
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
    }

    /// <summary>A failure (the page is gone) reads as <see cref="KeyReply.NotHandled"/>, so that Back still leaves.</summary>
    internal KeyReply Key(Windows.System.VirtualKey key, bool down, bool repeat)
    {
        var reply = bale_ui_key(_handle, (int)key, down ? 1 : 0, repeat ? 1 : 0);
        return reply >= 0 ? (KeyReply)reply : KeyReply.NotHandled;
    }

    internal void SetFocused(bool focused) => Check("focus", bale_ui_focus(_handle, focused ? 1 : 0));

    internal void Resize(float width, float height, float scale) => Check("resize", bale_ui_resize(_handle, width, height, scale));

    internal void Suspend() => Check("suspend", bale_ui_suspend(_handle));

    internal void Resume() => Check("resume", bale_ui_resume(_handle));

    /// <summary>Gives the grid <see cref="Bale.Core.Browse.RustGridItems"/>' JSON: replacing its items, or after them.</summary>
    internal void SetItems(string json, bool append)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("items", bale_ui_grid_set_items(_handle, text, (nuint)bytes.Length, append ? 1 : 0));
    }

    internal void SetState(GridState state, string? heading = null, string? hint = null)
    {
        var first = Encoding.UTF8.GetBytes(heading ?? string.Empty);
        var second = Encoding.UTF8.GetBytes(hint ?? string.Empty);
        fixed (byte* a = first)
        fixed (byte* b = second)
            Check("state", bale_ui_grid_set_state(_handle, (int)state, a, (nuint)first.Length, b, (nuint)second.Length));
    }

    internal void SetMore(GridMore more) => Check("more", bale_ui_grid_set_more(_handle, (int)more));

    /// <summary>The picture of <paramref name="key"/> is the file at <paramref name="path"/>, or null when it can't be had.</summary>
    internal void Picture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("picture", bale_ui_grid_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    internal void FocusItem(int index) => Check("focus item", bale_ui_grid_focus_item(_handle, index));

    /// <summary>The title line's count, caption and pills: <see cref="Bale.Core.Browse.RustGridPages.HeaderJson"/>.</summary>
    internal void SetHeader(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("header", bale_ui_grid_set_header(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Puts focus on the header's pill <paramref name="index"/>.</summary>
    internal void FocusControl(int index) => Check("focus control", bale_ui_grid_focus_control(_handle, index));

    /// <summary>The button under an empty page's message or an error's Retry (Clear filters); null removes it.</summary>
    internal void SetAction(string? label)
    {
        var bytes = Encoding.UTF8.GetBytes(label ?? string.Empty);
        fixed (byte* text = bytes) Check("action", bale_ui_grid_set_action(_handle, text, (nuint)bytes.Length));
    }

    // The DLL posts events to this thread's queue; the open page is the only one that gets them.
    [UnmanagedCallersOnly]
    private static void OnGridEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._events?.Invoke((GridEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            // An exception must not cross into Rust.
            Log.Error("Rust grid event", ex);
        }
    }

    /// <summary>The DLL's measurements as JSON, of the open page or of the process alone.</summary>
    internal static string Stats()
    {
        byte* text = null;
        nuint length = 0;
        var hr = bale_ui_stats(Current?._handle ?? 0, &text, &length);
        if (hr < 0) return $"unavailable (0x{unchecked((uint)hr):X8})";
        try
        {
            return Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

    public void Dispose()
    {
        if (_handle == 0) return;
        Check("close", bale_ui_close(_handle));
        _handle = 0;
        _events = null;
        if (ReferenceEquals(Current, this)) Current = null;
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust UI: {what} failed 0x{unchecked((uint)hr):X8}");
    }
}
#endif
