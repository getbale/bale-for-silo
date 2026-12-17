using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// bale_ui.dll's menu panel slot (ABI 38): a floating menu panel drawn in Rust beside whatever page is open, Rust or XAML.
/// One per thread; a newer one ends the older. UI thread only.
/// </summary>
internal sealed unsafe partial class RustPanel : IDisposable
{
    private const uint ExpectedAbi = RustUi.ExpectedAbi;
    private const string Library = "bale_ui.dll";

    internal enum EventKind { Focus = 1, Choose = 2, Back = 3 }

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_update(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_key(ulong handle, int key, int isDown, int isRepeat);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_focus(ulong handle, int focused);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_power(ulong handle, int resumed);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_stats(ulong handle, byte** text, nuint* length);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_panel_close(ulong handle);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
#endif

    private ulong _handle;
    private Action<EventKind, int, string>? _events;

    private RustPanel(ulong handle, Action<EventKind, int, string> events)
    {
        _handle = handle;
        _events = events;
    }

    internal static RustPanel? Current { get; private set; }

#if DEBUG_SERVER
    internal static string? LastOpenFailure { get; private set; }
#endif

    internal bool IsOpen => _handle != 0;

    /// <summary>The host element of the open panel (set by OverlayMenuPanel), whose keys are Rust's.</summary>
    internal static object? Host { get; set; }

    /// <summary>Whether <paramref name="source"/> is the open Rust panel's host: no router moves focus from it.</summary>
    internal static bool OwnsKeys(object? source) => Current is { IsOpen: true } && source is not null && ReferenceEquals(source, Host);

    /// <summary>Opens an empty panel (drawn once <see cref="Set"/> says what it is); null (and logged) when it can't.</summary>
    internal static RustPanel? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<EventKind, int, string> events)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            if (!(width >= 1 && height >= 1)) return Failed($"panel not opened: host size {width}x{height}");
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi) return Failed($"bale_ui ABI {abi}, expected {ExpectedAbi}");
            Current?.Dispose();
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            fixed (byte* path = assets)
                hr = bale_ui_panel_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                    &OnEvent, &handle);
            if (hr < 0 || handle == 0) return Failed($"bale_ui_panel_open failed 0x{unchecked((uint)hr):X8}");
#if DEBUG_SERVER
            LastOpenFailure = null;
#endif
            Current = new RustPanel(handle, events);
            return Current;
        }
        catch (Exception ex)
        {
            Log.Error("Rust panel open", ex);
            return Failed(ex.GetType().Name + ": " + ex.Message);
        }
        finally
        {
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
        }
    }

    private static RustPanel? Failed(string why)
    {
#if DEBUG_SERVER
        LastOpenFailure = why;
#endif
        Log.Info("Rust panel: " + why);
        return null;
    }

    internal void Set(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes)
            Check("set", bale_ui_panel_set(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>New row state for the open panel (same JSON as <see cref="Set"/>): focus and scroll stay where they are.</summary>
    internal void Update(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes)
            Check("update", bale_ui_panel_update(_handle, text, (nuint)bytes.Length));
    }

    internal RustUi.KeyReply Key(Windows.System.VirtualKey key, bool down, bool repeat)
    {
        var reply = bale_ui_panel_key(_handle, (int)key, down ? 1 : 0, repeat ? 1 : 0);
#if DEBUG_SERVER
        if (!repeat) DebugNavigationHistory.Shared.Add("key", $"rust panel {key} {(down ? "down" : "up")} reply={reply}");
#endif
        return reply >= 0 ? (RustUi.KeyReply)reply : RustUi.KeyReply.NotHandled;
    }

    internal void SetFocused(bool focused) => Check("focus", bale_ui_panel_focus(_handle, focused ? 1 : 0));

    internal void Resize(float width, float height, float scale)
    {
        if (width >= 1 && height >= 1) Check("resize", bale_ui_panel_resize(_handle, width, height, scale));
    }

    internal void Suspend() => Check("suspend", bale_ui_panel_power(_handle, 0));

    internal void Resume() => Check("resume", bale_ui_panel_power(_handle, 1));

#if DEBUG_SERVER
    internal static string Stats()
    {
        if (Current is not { IsOpen: true } panel) return "{\"open\":false}";
        byte* ptr = null;
        nuint length = 0;
        var hr = bale_ui_panel_stats(panel._handle, &ptr, &length);
        if (hr < 0 || ptr is null) return "{\"open\":false}";
        try
        {
            return Encoding.UTF8.GetString(ptr, checked((int)length));
        }
        finally
        {
            bale_ui_free(ptr, length);
        }
    }
#endif

    public void Dispose()
    {
        if (_handle == 0) return;
        var handle = _handle;
        _handle = 0;
        _events = null;
        if (ReferenceEquals(Current, this)) Current = null;
        _ = bale_ui_panel_close(handle);
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust panel {what} failed 0x{unchecked((uint)hr):X8}");
    }

    [UnmanagedCallersOnly]
    private static void OnEvent(int kind, int index, int extra, byte* text, nuint length)
    {
        try
        {
            var events = Current?._events;
            if (events is null) return;
            var name = text is not null && length > 0 ? Encoding.UTF8.GetString(text, checked((int)length)) : string.Empty;
            events((EventKind)kind, index, name);
        }
        catch (Exception ex)
        {
            Log.Error("Rust panel event", ex);
        }
    }
}
