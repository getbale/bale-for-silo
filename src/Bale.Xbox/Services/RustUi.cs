using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// bale-ui (native/bale-native): what is drawn in Rust inside a XAML element of its own: the player's controls, and the debug server's
/// `rust-home`. The pages have their place in <see cref="PagesWindow"/>.
/// UI thread only, except the DLL's own threads. A handle is a number the DLL checks, so a late or second call is safe.
/// </summary>
internal sealed unsafe partial class RustUi : IDisposable
{
    internal const uint ExpectedAbi = 126;
    private const string Library = "bale_native";

    /// <summary>What became of a key (the DLL's Reply).</summary>
    internal enum KeyReply { NotHandled = 0, Handled = 1, LeaveUp = 2, LeaveBack = 3, GoBack = 4 }

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_key(ulong handle, int key, int isDown, int isRepeat);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_focus(ulong handle, int focused);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_suspend(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resume(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_close(ulong handle, int transition);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_open_layer(ulong player, nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);

    private enum PageKind { Home, Player }

    private ulong _handle;

    private RustUi(ulong handle) => _handle = handle;

    /// <summary>What is open, if anything: there is one at a time.</summary>
    internal static RustUi? Current { get; private set; }

    /// <summary>False once closed, also when a newer one took its place (OpenPage).</summary>
    internal bool IsOpen => _handle != 0;

#if DEBUG_SERVER
    /// <summary>Opens the Home page in <paramref name="container"/>; null (and logged) when it can't.</summary>
    internal static RustUi? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale) => OpenPage(PageKind.Home, compositor, container, width, height, scale);
#endif

    /// <summary>Opens the layer that the player's face draws in; null (and logged) when it can't.</summary>
    /// <param name="player"><see cref="PlayerHost.Id"/>.</param>
    internal static RustUi? OpenPlayer(ulong player, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale) =>
        OpenPage(PageKind.Player, compositor, container, width, height, scale, player);

    private static RustUi? Failed(string why)
    {
        Log.Info("Rust UI: " + why);
        return null;
    }

    private static RustUi? OpenPage(PageKind kind, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale, ulong player = 0)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            if (!(width >= 1 && height >= 1)) return Failed($"{kind} not opened: host size {width}x{height}");
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi)
            {
                return Failed($"bale_ui ABI {abi}, expected {ExpectedAbi}");
            }
            // The newest wins: the next episode's player opens before the one before is gone, which sees IsOpen false.
            Current?.Close();
            // References for this call only: Rust adds its own for what it keeps.
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = AssetsPath();
            ulong handle = 0;
            int hr;
#if DEBUG_SERVER
            if (kind == PageKind.Home)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            }
            else
#endif
            {
                fixed (byte* path = assets)
                    hr = bale_player_open_layer(player, nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            }
            if (hr < 0)
            {
                return Failed($"{kind} open failed 0x{unchecked((uint)hr):X8}");
            }
            return Current = new RustUi(handle);
        }
        catch (Exception ex)
        {
            // Includes a missing DLL: not every debug build packages it.
            return Failed($"{kind} open failed ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
        }
        finally
        {
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
    }

    /// <summary>The folder with the pictures that are drawn, as UTF-8.</summary>
    internal static byte[] AssetsPath() =>
        Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));

    private readonly HashSet<Windows.System.VirtualKey> _pressed = new();

    /// <summary>A failure (the page is gone) reads as <see cref="KeyReply.NotHandled"/>, so that Back still leaves.</summary>
    internal KeyReply Key(Windows.System.VirtualKey key, bool down, bool repeat)
    {
        // A release whose press this page never got (the press closed a menu or panel above it, or moved focus
        // here) is not the page's: Back's release would leave the page a second time.
        if (down) _pressed.Add(key);
        else if (!_pressed.Remove(key))
        {
#if DEBUG_SERVER
            DebugNavigationHistory.Add("key", $"rust page {key} up dropped (press went elsewhere)");
#endif
            return KeyReply.NotHandled;
        }
        var reply = bale_ui_key(_handle, (int)key, down ? 1 : 0, repeat ? 1 : 0);
        // navlog "key": what reached the Rust page and what it did (a release from the page before shows here).
#if DEBUG_SERVER
        if (!repeat) DebugNavigationHistory.Add("key", $"rust page {key} {(down ? "down" : "up")} reply={reply}");
#endif
        return reply >= 0 ? (KeyReply)reply : KeyReply.NotHandled;
    }

    internal void SetFocused(bool focused) => Check("focus", bale_ui_focus(_handle, focused ? 1 : 0));

    internal void Resize(float width, float height, float scale) => Check("resize", bale_ui_resize(_handle, width, height, scale));

    internal void Suspend() => Check("suspend", bale_ui_suspend(_handle));

    internal void Resume() => Check("resume", bale_ui_resume(_handle));

    public void Dispose() => Close();

    private void Close()
    {
        if (_handle == 0) return;
        Check("close", bale_ui_close(_handle, 0));
        _handle = 0;
        if (ReferenceEquals(Current, this)) Current = null;
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust UI: {what} failed 0x{unchecked((uint)hr):X8}");
    }
}
