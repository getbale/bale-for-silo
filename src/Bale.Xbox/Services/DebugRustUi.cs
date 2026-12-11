#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// bale_ui.dll (native/bale-ui-ffi): a page drawn in Rust inside a XAML element, for the debug command `rust-home`.
/// UI thread only, except the DLL's own threads. A handle is a number the DLL checks, so a late or second call is safe.
/// </summary>
internal sealed unsafe partial class DebugRustUi : IDisposable
{
    private const uint ExpectedAbi = 1;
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

    private ulong _handle;

    private DebugRustUi(ulong handle) => _handle = handle;

    /// <summary>The page that is open, if any: there is one at a time.</summary>
    internal static DebugRustUi? Current { get; private set; }

    /// <summary>Opens the Home page in <paramref name="container"/>; null (and logged) when it can't.</summary>
    internal static DebugRustUi? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi)
            {
                Log.Info($"Rust home: bale_ui ABI {abi}, expected {ExpectedAbi}");
                return null;
            }
            // References for this call only: Rust adds its own for what it keeps.
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            fixed (byte* path = assets)
                hr = bale_ui_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            if (hr < 0)
            {
                Log.Info($"Rust home: open failed 0x{unchecked((uint)hr):X8}");
                return null;
            }
            return Current = new DebugRustUi(handle);
        }
        catch (Exception ex)
        {
            // Includes a missing DLL: not every debug build packages it.
            Log.Info($"Rust home: open failed ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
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
        if (ReferenceEquals(Current, this)) Current = null;
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust home: {what} failed 0x{unchecked((uint)hr):X8}");
    }
}
#endif
