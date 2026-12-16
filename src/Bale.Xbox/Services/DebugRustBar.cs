#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// bale_ui.dll's top-bar slot (ABI 29): the shell's wordmark and tabs drawn in Rust beside whatever page is open. It
/// takes no keys and sends no events. One per thread; a newer one ends the older. UI thread only.
/// </summary>
internal sealed unsafe partial class DebugRustBar : IDisposable
{
    private const uint ExpectedAbi = 36;
    private const string Library = "bale_ui.dll";

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_close(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_shell_memory(byte* text, nuint capacity, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_tab_center(ulong handle, uint index, float* center);

    private ulong _handle;
    private string? _sent;

    private DebugRustBar(ulong handle) => _handle = handle;

    internal static DebugRustBar? Current { get; private set; }

    internal static string? LastOpenFailure { get; private set; }

    internal bool IsOpen => _handle != 0;

    /// <summary>The host size (epx) and scale last given at open or resize, for `rust-shell stats`.</summary>
    internal (float Width, float Height, float Scale) Size { get; private set; }

    /// <summary>The tab count and focused tab of the last send, for `rust-shell stats`.</summary>
    internal string Tabs { get; set; } = "none sent";

    /// <summary>Opens an empty bar (drawn once <see cref="Set"/> says what it is); null (and logged) when it can't.</summary>
    internal static DebugRustBar? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            if (!(width >= 1 && height >= 1)) return Failed($"bar not opened: host size {width}x{height}");
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi) return Failed($"bale_ui ABI {abi}, expected {ExpectedAbi}");
            Current?.Dispose();
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            fixed (byte* path = assets)
                hr = bale_ui_bar_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            if (hr < 0 || handle == 0) return Failed($"bale_ui_bar_open failed 0x{unchecked((uint)hr):X8}");
            LastOpenFailure = null;
            Current = new DebugRustBar(handle) { Size = (width, height, scale) };
            return Current;
        }
        catch (Exception ex)
        {
            Log.Error("Rust bar open", ex);
            return Failed(ex.GetType().Name + ": " + ex.Message);
        }
        finally
        {
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
        }
    }

    private static DebugRustBar? Failed(string why)
    {
        LastOpenFailure = why;
        Log.Info("Rust bar: " + why);
        return null;
    }

    /// <summary>The bar as it is now; sent only when it changed (only states changed: Rust animates).</summary>
    internal void Set(string json)
    {
        if (json == _sent) return;
        _sent = json;
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes)
            Check("set", bale_ui_bar_set(_handle, text, (nuint)bytes.Length));
    }

    internal void Resize(float width, float height, float scale)
    {
        if (!(width >= 1 && height >= 1)) return;
        Size = (width, height, scale);
        Check("resize", bale_ui_bar_resize(_handle, width, height, scale));
    }

    /// <summary>Tab <paramref name="index"/>'s centre in the bar's slot (epx), as the Rust bar lays it out; null when it
    /// has no such tab.</summary>
    internal double? TabCenter(int index)
    {
        if (_handle == 0 || index < 0) return null;
        float center = 0;
        return bale_ui_bar_tab_center(_handle, (uint)index, &center) >= 0 ? center : null;
    }

    /// <summary>bale_ui's shell drawing memory (shared device and text engine counts, each slot's surfaces and
    /// shadows), for `rust-shell stats`.</summary>
    internal static string ShellMemory()
    {
        var buffer = new byte[1024];
        nuint length = 0;
        fixed (byte* text = buffer)
            if (bale_ui_shell_memory(text, (nuint)buffer.Length, &length) < 0) return "unavailable";
        return Encoding.UTF8.GetString(buffer, 0, (int)Math.Min((nuint)buffer.Length, length));
    }

    private void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust bar {what} failed 0x{unchecked((uint)hr):X8}");
    }

    public void Dispose()
    {
        if (_handle == 0) return;
        bale_ui_bar_close(_handle);
        _handle = 0;
        if (ReferenceEquals(Current, this)) Current = null;
    }
}
#endif
