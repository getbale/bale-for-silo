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
    internal const uint ExpectedAbi = 86;
    private const string Library = "bale_native";

    /// <summary>What became of a key (the DLL's Reply).</summary>
    internal enum KeyReply { NotHandled = 0, Handled = 1, LeaveUp = 2, LeaveBack = 3, GoBack = 4 }

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_key(ulong handle, int key, int isDown, int isRepeat);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_focus(ulong handle, int focused);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_set_accent(ulong handle, uint argb);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_suspend(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resume(ulong handle);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_stats(ulong handle, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_describe(ulong app, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_fail_next_call(byte* name, nuint length, int isEmpty);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_focus_action(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_trueline(ulong handle, byte** text, nuint* length);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_close(ulong handle, int transition);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_show(ulong handle, int visible);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_progress(ulong handle, float fraction, int flags, byte* elapsed, nuint elapsedLength, byte* remaining, nuint remainingLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_focus(ulong handle, int button);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_overlay(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_shelf(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_shelf_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_shell_fail(int isOn);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_fail_opens(int isOn);
#endif

    private enum PageKind { Home, Player }

    /// <summary>The player controls' events (ABI 19): a button or the bar (-1) chosen, focus, the scrub preview moved.</summary>
    internal enum PlayerEventKind { Chosen = 1, Focus = 3, Nudge = 4 }

    private ulong _handle;
    private Action<PlayerEventKind, int, int, string>? _playerEvents;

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

    /// <summary>Opens the player controls (hidden until <see cref="ShowPlayer"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenPlayer(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<PlayerEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Player, compositor, container, width, height, scale);
        if (page is not null) page._playerEvents = events;
        return page;
    }

    internal void SetPlayer(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("player", bale_ui_player_set(_handle, text, (nuint)bytes.Length));
    }

    internal void ShowPlayer(bool visible) => Check("player show", bale_ui_player_show(_handle, visible ? 1 : 0));

    internal void PlayerProgress(double fraction, bool playing, bool scrubbing, string elapsed, string remaining)
    {
        var e = Encoding.UTF8.GetBytes(elapsed);
        var r = Encoding.UTF8.GetBytes(remaining);
        fixed (byte* pe = e)
        fixed (byte* pr = r)
            Check("player progress", bale_ui_player_progress(_handle, (float)fraction, (playing ? 1 : 0) | (scrubbing ? 2 : 0),
                pe, (nuint)e.Length, pr, (nuint)r.Length));
    }

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_ui_player_measure(ulong handle, byte* text, nuint length, float size, uint weight, float width, float line, float* result);

    internal double MeasurePlayer(string label, double size, uint weight, double width = 0, double line = 0)
    {
        if (label.Length == 0) return 0;
        var bytes = Encoding.UTF8.GetBytes(label);
        float result = 0;
        fixed (byte* text = bytes)
            Check("player measure", bale_ui_player_measure(_handle, text, (nuint)bytes.Length, (float)size, weight,
                (float)width, (float)(line > 0 ? line : size * 1.21), &result));
        return result;
    }

    /// <summary>The player's overlay parts (skip pill, buffering pill, Up Next card) as pieces in epx.</summary>
    internal void PlayerOverlay(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("player overlay", bale_ui_player_overlay(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>The Options shelf's model (bale_ui_player_shelf's JSON) over the controls; null closes it.</summary>
    internal void PlayerShelf(string? json)
    {
        byte[] bytes = json is null ? [] : Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("player shelf", bale_ui_player_shelf(_handle, json is null ? null : text, (nuint)bytes.Length));
    }

    /// <summary>The cached file of chapter thumbnail <paramref name="key"/>; null: none can be had (a plain tile).</summary>
    internal void PlayerShelfPicture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("player shelf picture", bale_ui_player_shelf_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    internal void FocusPlayer(int button) => Check("player focus", bale_ui_player_focus(_handle, button));

    [UnmanagedCallersOnly]
    private static void OnPlayerEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._playerEvents?.Invoke((PlayerEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust player event", ex);
        }
    }

#if DEBUG_SERVER
    private static string? _lastOpenFailure;

    /// <summary>Why what is on screen couldn't be opened (shown by the debug server's stats); null when it could.</summary>
    internal static string? LastOpenFailure => PagesWindow.InPlayersPlace is null ? PagesWindow.DebugOpenFailure : _lastOpenFailure;
#endif

    private static RustUi? Failed(string why)
    {
#if DEBUG_SERVER
        _lastOpenFailure = why;
#endif
        Log.Info("Rust UI: " + why);
        return null;
    }

    private static RustUi? OpenPage(PageKind kind, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale)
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
                    hr = bale_ui_player_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnPlayerEvent, &handle);
            }
            if (hr < 0)
            {
                return Failed($"{kind} open failed 0x{unchecked((uint)hr):X8}");
            }
#if DEBUG_SERVER
            _lastOpenFailure = null;
#endif
            var opened = Current = new RustUi(handle);
            opened.SendAccent();
            return opened;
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

    private static readonly Windows.UI.ViewManagement.AccessibilitySettings Accessibility = new();

    /// <summary>
    /// Once, with the window: what is drawn follows the viewer's accent (ProfileAccent: Settings › Appearance › Accent colour) and high
    /// contrast's system colour (ui-tokens "Xbox high contrast on").
    /// </summary>
    internal static void HookAccent()
    {
        var dispatcher = Windows.UI.Core.CoreWindow.GetForCurrentThread()?.Dispatcher;
        Accessibility.HighContrastChanged += (_, _) =>
            _ = dispatcher?.RunAsync(Windows.UI.Core.CoreDispatcherPriority.Normal, SendAccents);
        ProfileAccent.Changed += SendAccents;
    }

    /// <summary>The accent is another one, or high contrast went on or off.</summary>
    internal static event Action? AccentChanged;

    private static void SendAccents()
    {
        Current?.SendAccent();
        AccentChanged?.Invoke();
    }

    /// <summary>The folder with the pictures that are drawn, as UTF-8.</summary>
    internal static byte[] AssetsPath() =>
        Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));

    /// <summary>The accent for marks as ARGB.</summary>
    internal static uint AccentArgb() => HighContrastText() ?? ProfileAccent.Mark;

    /// <summary>The same for accent text.</summary>
    internal static uint AccentTextArgb() => HighContrastText() ?? ProfileAccent.Text;

    /// <summary>The system's text colour as ARGB; null without high contrast.</summary>
    private static uint? HighContrastText()
    {
        if (!Accessibility.HighContrast) return null;
        var c = new Windows.UI.ViewManagement.UISettings().UIElementColor(Windows.UI.ViewManagement.UIElementType.WindowText);
        return (uint)c.A << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B;
    }

    private void SendAccent() => Check("accent", bale_ui_set_accent(_handle, AccentArgb()));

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
            DebugNavigationHistory.Shared.Add("key", $"rust page {key} up dropped (press went elsewhere)");
#endif
            return KeyReply.NotHandled;
        }
        var reply = bale_ui_key(_handle, (int)key, down ? 1 : 0, repeat ? 1 : 0);
        // navlog "key": what reached the Rust page and what it did (a release from the page before shows here).
#if DEBUG_SERVER
        if (!repeat) DebugNavigationHistory.Shared.Add("key", $"rust page {key} {(down ? "down" : "up")} reply={reply}");
#endif
        return reply >= 0 ? (KeyReply)reply : KeyReply.NotHandled;
    }

    internal void SetFocused(bool focused) => Check("focus", bale_ui_focus(_handle, focused ? 1 : 0));

    internal void Resize(float width, float height, float scale) => Check("resize", bale_ui_resize(_handle, width, height, scale));

    internal void Suspend() => Check("suspend", bale_ui_suspend(_handle));

    internal void Resume() => Check("resume", bale_ui_resume(_handle));

#if DEBUG_SERVER
    /// <summary>What a page that is open or was shows and how; empty when it can't say.</summary>
    internal static string Describe(AppPage page)
    {
        byte* text = null;
        nuint length = 0;
        if (bale_app_describe(page.Id, &text, &length) != 0) return string.Empty;
        try
        {
            return Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

    /// <summary>Focus goes to the first button of a title's page.</summary>
    internal static void FocusFirstAction(ulong page) => Check("focus action", bale_ui_detail_focus_action(page, 0));

    /// <summary>The shell's bar ends as if it had failed, and no other opens until this is off again.</summary>
    internal static void FailShell(bool isOn) => bale_app_shell_fail(isOn ? 1 : 0);

    /// <summary>No page can be drawn, as if each had failed, until this is off again.</summary>
    internal static void FailOpens(bool isOn)
    {
        FailsOpens = isOn;
        bale_app_fail_opens(isOn ? 1 : 0);
    }

    internal static bool FailsOpens { get; private set; }

    /// <summary>The next call with this name (a <c>Call</c>'s in native/bale-app) that a page makes itself gets no answer.</summary>
    /// <param name="empty">It gets the answer of a server that has nothing instead, for a call that can be answered so.</param>
    internal static void FailNextAppCall(string name, bool empty = false)
    {
        var bytes = Encoding.UTF8.GetBytes(name);
        fixed (byte* text = bytes) bale_app_fail_next_call(text, (nuint)bytes.Length, empty ? 1 : 0);
    }

    /// <summary>The DLL's measurements as JSON, of what is drawn in the player's place or of the page on screen, or of the process alone.</summary>
    internal static string Stats()
    {
        byte* text = null;
        nuint length = 0;
        var hr = bale_ui_stats(Current?._handle ?? PagesWindow.DebugPageHandle, &text, &length);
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

    /// <summary>The open landing, grid or Detail page at rest as Trueline screen JSON (epx from the screen's top left), or null
    /// with the reason: no Rust page, Home (not supported), or a page not built yet.</summary>
    internal static (string? Json, string Reason) Trueline()
    {
        if ((Current?._handle ?? PagesWindow.DebugPageHandle) is not (not 0 and var open)) return (null, "no Rust page is open");
        byte* text = null;
        nuint length = 0;
        var hr = bale_ui_trueline(open, &text, &length);
        if (hr == unchecked((int)0x80004001)) return (null, "this Rust page has no Trueline export (Home)");
        if (hr < 0) return (null, $"bale_ui_trueline failed (0x{unchecked((uint)hr):X8})");
        if (hr == 1 || text == null) return (null, "the page is not built yet");
        try
        {
            return (Encoding.UTF8.GetString(text, checked((int)length)), "");
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }
#endif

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
