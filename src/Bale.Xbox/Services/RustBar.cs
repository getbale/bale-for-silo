using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// bale_ui.dll's bar slots (ABI 58): the shell's wordmark and tabs (<see cref="RustBarKind.Top"/>), or a pushed,
/// sign-in or profile page's back bar (<see cref="RustBarKind.Back"/>, ui-components B.4 Back bar), drawn in Rust
/// beside whatever page is open. It takes no keys and sends no events. One of each kind per thread; a newer one ends
/// the older of its kind. UI thread only.
/// </summary>
internal sealed unsafe partial class RustBar : IDisposable
{
    private const uint ExpectedAbi = RustUi.ExpectedAbi;
    private const string Library = "bale_ui.dll";

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, uint kind, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_close(ulong handle);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_shell_memory(byte* text, nuint capacity, nuint* length);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_tab_center(ulong handle, uint index, float* center);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_bar_toast_room(ulong handle, float* room);

    private ulong _handle;
    private string? _sent;

    private RustBar(ulong handle, RustBarKind kind) => (_handle, _kind) = (handle, kind);

    /// <summary>The shell's open top bar (not a back bar).</summary>
    internal static RustBar? Current { get; private set; }

    private readonly RustBarKind _kind;

#if DEBUG_SERVER
    internal static string? LastOpenFailure { get; private set; }

    /// <summary>POST /rust-shell?fail=on: every open fails (as a real failure would), for the bar-down path.</summary>
    internal static bool FailOpens { get; set; }
#endif

    internal bool IsOpen => _handle != 0;

#if DEBUG_SERVER
    /// <summary>The host size (epx) and scale last given at open or resize, for `rust-shell stats`.</summary>
    internal (float Width, float Height, float Scale) Size { get; private set; }

    /// <summary>The tab count and focused tab of the last send, for `rust-shell stats`.</summary>
    internal string Tabs { get; set; } = "none sent";
#endif

    /// <summary>Opens an empty bar (drawn once <see cref="Set"/> says what it is); null (and logged) when it can't.</summary>
    internal static RustBar? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, RustBarKind kind = RustBarKind.Top)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            if (!(width >= 1 && height >= 1)) return Failed($"bar not opened: host size {width}x{height}", kind);
#if DEBUG_SERVER
            if (FailOpens) return Failed("forced by rust-shell?fail=on", kind);
#endif
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi) return Failed($"bale_ui ABI {abi}, expected {ExpectedAbi}", kind);
            if (kind == RustBarKind.Top) Current?.Dispose();
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            fixed (byte* path = assets)
                hr = bale_ui_bar_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, (uint)kind, &handle);
            if (hr < 0 || handle == 0) return Failed($"bale_ui_bar_open failed 0x{unchecked((uint)hr):X8}", kind);
#if DEBUG_SERVER
            if (kind == RustBarKind.Top) LastOpenFailure = null;
#endif
            var bar = new RustBar(handle, kind);
#if DEBUG_SERVER
            bar.Size = (width, height, scale);
#endif
            if (kind == RustBarKind.Top) Current = bar;
            return bar;
        }
        catch (Exception ex)
        {
            Log.Error("Rust bar open", ex);
            return Failed(ex.GetType().Name + ": " + ex.Message, kind);
        }
        finally
        {
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
        }
    }

    private static RustBar? Failed(string why, RustBarKind kind)
    {
#if DEBUG_SERVER
        if (kind == RustBarKind.Top) LastOpenFailure = why;
#endif
        // Once per attempt: ShellPage leaves the bar down and tries again on the next page or app resume (FailRustBar);
        // a back bar tries again when its page is shown again (BackBar).
        Log.Error(kind == RustBarKind.Back ? "Rust back bar" : "Rust bar", new InvalidOperationException(why));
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
#if DEBUG_SERVER
        Size = (width, height, scale);
#endif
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

    /// <summary>Where a toast goes in the bar's slot (epx), as the Rust bar lays it out: the rightmost control (the avatar,
    /// or Back at its widest) and the leftmost x the toast may reach (the tab group's right edge at its widest, else the
    /// wordmark's). Null before it has a place.</summary>
    internal (Windows.Foundation.Rect Control, double Limit)? ToastRoom()
    {
        if (_handle == 0) return null;
        var room = stackalloc float[5];
        if (bale_ui_bar_toast_room(_handle, room) != 0) return null;
        return (new Windows.Foundation.Rect(room[0], room[1], room[2], room[3]), room[4]);
    }

#if DEBUG_SERVER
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
#endif

    private void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust {(_kind == RustBarKind.Back ? "back bar" : "bar")} {what} failed 0x{unchecked((uint)hr):X8}");
    }

    public void Dispose()
    {
        if (_handle == 0) return;
        bale_ui_bar_close(_handle);
        _handle = 0;
        if (ReferenceEquals(Current, this)) Current = null;
    }
}

/// <summary>bale_ui_bar_open's kinds: each has its own slot.</summary>
internal enum RustBarKind : uint
{
    Top = 0,
    Back = 1,
}
