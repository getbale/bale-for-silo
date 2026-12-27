using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// bale-ui (native/bale-native): a page drawn in Rust inside a XAML element. Every page is Rust only, also what says that one couldn't
/// be drawn; the player's controls are drawn here too, and `rust-home` is the debug preview.
/// UI thread only, except the DLL's own threads. A handle is a number the DLL checks, so a late or second call is safe.
/// </summary>
internal sealed unsafe partial class RustUi : IDisposable
{
    internal const uint ExpectedAbi = 84;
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
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_trueline(ulong handle, byte** text, nuint* length);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_close(ulong handle, int transition);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_focus_action(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_show(ulong handle, int visible);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_progress(ulong handle, float fraction, int flags, byte* elapsed, nuint elapsedLength, byte* remaining, nuint remainingLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_focus(ulong handle, int button);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_overlay(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_shelf(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_shelf_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_open(ulong app, nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, byte* json, nuint length, delegate* unmanaged<byte*, nuint, void> requests, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_over_shell(ulong app, nint container, float width, float height, float scale);

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_back(ulong app, int isFirst, int hasFocus);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_shell_stats(ulong app, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_shell_fail(int isOn);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_fail_opens(int isOn);
#endif

    private enum PageKind { Home, App, Player, Shell }

    /// <summary>The player controls' events (ABI 19): a button or the bar (-1) chosen, focus, the scrub preview moved.</summary>
    internal enum PlayerEventKind { Chosen = 1, Focus = 3, Nudge = 4 }

    private ulong _handle;
    private Action<JsonElement>? _requests;
    private Action<PlayerEventKind, int, int, string>? _playerEvents;

    private RustUi(ulong handle) => _handle = handle;

    /// <summary>The page couldn't be drawn: what is open says so, with a Retry.</summary>
    internal bool IsFailure { get; private init; }

    /// <summary>The page that is open, if any: there is one at a time.</summary>
    internal static RustUi? Current { get; private set; }

    private static RustUi? _shell;

    /// <summary>False once closed, also when a newer page took the DLL's one page (OpenPage).</summary>
    internal bool IsOpen => _handle != 0;

    internal int ReturnSlot => Math.Max(0, bale_ui_return_slot(_handle));
    internal bool ArtworkPending => IsOpen && bale_ui_artwork_pending(_handle) == 1;

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_return_slot(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_artwork_pending(ulong handle);

#if DEBUG_SERVER
    /// <summary>Opens the Home page in <paramref name="container"/>; null (and logged) when it can't.</summary>
    internal static RustUi? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale) => OpenPage(PageKind.Home, compositor, container, width, height, scale);
#endif

    /// <summary>
    /// Opens a page whose logic is Rust (native/bale-native/src/app_abi); <paramref name="requests"/> gets what it wants
    /// done (host.rs's <c>Request</c>) on the UI thread, never inside a call to the DLL. Null (and logged) when it can't.
    /// </summary>
    /// <param name="attach"><see cref="AppPage.Attach"/>.</param>
    internal static RustUi? OpenApp(Func<AppPage> app, byte[] attach, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale, Action<JsonElement> requests)
    {
        var page = OpenPage(PageKind.App, compositor, container, width, height, scale, app, attach);
        if (page is not null) page._requests = requests;
        return page;
    }

    /// <summary>The same for the shell: it is drawn over the page that is open, which stays open.</summary>
    internal static RustUi? OpenShell(AppPage shell, byte[] attach, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale, Action<JsonElement> requests)
    {
        var opened = OpenPage(PageKind.Shell, compositor, container, width, height, scale, () => shell, attach);
        if (opened is not null) opened._requests = requests;
        return opened;
    }

    // The DLL posts requests to this thread's queue; the open page is the only one that makes them, beside the shell.
    [UnmanagedCallersOnly]
    private static void OnAppRequest(byte* text, nuint length) => OnRequest(Current, text, length);

    [UnmanagedCallersOnly]
    private static void OnShellRequest(byte* text, nuint length) => OnRequest(_shell, text, length);

    private static void OnRequest(RustUi? asking, byte* text, nuint length)
    {
        try
        {
            var reader = new Utf8JsonReader(new ReadOnlySpan<byte>(text, checked((int)length)));
            asking?._requests?.Invoke(JsonElement.ParseValue(ref reader));
        }
        catch (Exception ex)
        {
            // An exception must not cross into Rust.
            Log.Error("Rust page request", ex);
        }
    }

    /// <summary>
    /// Where an app page draws what lies over the shell, and how large that is; null takes the place back. False (and logged)
    /// when it can't draw there.
    /// </summary>
    internal bool SetOverShell(Windows.UI.Composition.ContainerVisual? container, float width, float height, float scale)
    {
        if (!IsOpen || App is not { } app) return false;
        nint native = 0;
        try
        {
            if (container is not null) native = WinRT.MarshalInspectable<object>.FromManaged(container);
            var hr = bale_app_over_shell(app.Id, native, width, height, scale);
            Check("over the shell", hr);
            return hr >= 0;
        }
        finally
        {
            if (native != 0) Marshal.Release(native);
        }
    }

    /// <summary>Back, for the shell that stands over the page on screen. True: it took it.</summary>
    /// <param name="isFirst">Before the page under the bar hears of it: an open menu closes. Else after it had no use for it.</param>
    /// <param name="hasFocus">That page has the focus.</param>
    internal bool Back(bool isFirst, bool hasFocus) => App is { } app && bale_app_back(app.Id, isFirst ? 1 : 0, hasFocus ? 1 : 0) == 1;

    /// <summary>The open page's own logic, when that is Rust.</summary>
    internal AppPage? App { get; private init; }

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

    /// <summary>Why the last open returned null (shown by the debug server's stats), or null after one that worked.</summary>
#if DEBUG_SERVER
    internal static string? LastOpenFailure { get; private set; }
#endif

    private static RustUi? Failed(string why)
    {
#if DEBUG_SERVER
        LastOpenFailure = why;
#endif
        Log.Info("Rust UI: " + why);
        return null;
    }

    private static RustUi? OpenPage(PageKind kind, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale,
        Func<AppPage>? app = null, byte[]? attach = null)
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
            // bale-ui holds one page per thread and refuses a second: a page pushed over another (a Collection
            // from the Collections list) opens before the old page's Unloaded. The newest page wins; the old one
            // sees IsOpen false and opens again when it is shown again.
            // The shell has a place of its own, over the page.
            if (kind is PageKind.Shell) _shell?.Close(false);
            else Current?.Close(PageFrame.IsTransitioning && kind is PageKind.App);
            // References for this call only: Rust adds its own for what it keeps.
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            var appPage = app?.Invoke();
#if DEBUG_SERVER
            if (kind == PageKind.Home)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            }
            else
#endif
            if (appPage is not null)
            {
                delegate* unmanaged<byte*, nuint, void> requests = &OnAppRequest;
                if (kind is PageKind.Shell) requests = &OnShellRequest;
                fixed (byte* path = assets)
                fixed (byte* json = attach)
                    hr = bale_app_open(appPage.Id, nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        json, (nuint)attach!.Length, requests, &handle);
            }
            else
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
            LastOpenFailure = null;
            if (hr == 1 && FailsOpens) _ = Failed("page open forced to fail by rust-pages?fail=on");
            else
#endif
            if (hr == 1) _ = Failed("the page couldn't be drawn, and says so");
            var opened = new RustUi(handle) { App = appPage, IsFailure = hr == 1 };
            if (kind is PageKind.Shell) _shell = opened;
            else Current = opened;
            HookAccent();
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
    private static bool _accentHooked;

    /// <summary>
    /// Once: the open page follows the viewer's accent (ProfileAccent: Settings › Appearance › Accent colour) and high
    /// contrast's system colour (ui-tokens "Xbox high contrast on"), and the shell's bar too.
    /// </summary>
    private static void HookAccent()
    {
        if (_accentHooked) return;
        _accentHooked = true;
        var dispatcher = Windows.UI.Core.CoreWindow.GetForCurrentThread()?.Dispatcher;
        Accessibility.HighContrastChanged += (_, _) =>
            _ = dispatcher?.RunAsync(Windows.UI.Core.CoreDispatcherPriority.Normal, SendAccents);
        ProfileAccent.Changed += SendAccents;
    }

    private static void SendAccents()
    {
        Current?.SendAccent();
        _shell?.SendAccent();
    }

    /// <summary>The accent ARGB the XAML pages draw with now.</summary>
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
        if (!repeat) DebugNavigationHistory.Shared.Add("key", DebugKeyLine(key, down, reply));
#endif
        return reply >= 0 ? (KeyReply)reply : KeyReply.NotHandled;
    }

#if DEBUG_SERVER
    /// <summary>A press in the bar says where focus is after it: <c>shell Right -> tab2 menu=none reply=Handled</c>.</summary>
    private string DebugKeyLine(Windows.System.VirtualKey key, bool down, int reply)
    {
        if (!ReferenceEquals(this, _shell)) return $"rust page {key} {(down ? "down" : "up")} reply={reply}";
        if (!down) return $"shell {key} up reply={reply}";
        var focus = (App is { } app ? DescribeApp(app) : string.Empty).Split('\n')[0].Replace("rust shell ", string.Empty, StringComparison.Ordinal);
        return $"shell {key} -> {(focus.Length == 0 ? "nothing" : focus)} reply={reply}";
    }
#endif

    internal void SetFocused(bool focused) => Check("focus", bale_ui_focus(_handle, focused ? 1 : 0));

    internal void Resize(float width, float height, float scale) => Check("resize", bale_ui_resize(_handle, width, height, scale));

    internal void Suspend() => Check("suspend", bale_ui_suspend(_handle));

    internal void Resume() => Check("resume", bale_ui_resume(_handle));

    internal void FocusAction(int index) => Check("focus action", bale_ui_detail_focus_action(_handle, index));

#if DEBUG_SERVER
    /// <summary>What the open page shows and how, when its logic is Rust; empty for the others.</summary>
    internal static string DescribeApp() => Current?.App is { } app ? DescribeApp(app) : string.Empty;

    /// <summary>The same of a page that is open or was.</summary>
    internal static string DescribeApp(AppPage app)
    {
        byte* text = null;
        nuint length = 0;
        if (bale_app_describe(app.Id, &text, &length) != 0) return string.Empty;
        try
        {
            return Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

    /// <summary>What the shell draws and what has focus in it; <paramref name="shell"/>: null when there is none.</summary>
    internal static string ShellStats(AppPage? shell)
    {
        byte* text = null;
        nuint length = 0;
        if (bale_app_shell_stats(shell?.Id ?? 0, &text, &length) != 0) return "rust-shell: unavailable\n";
        try
        {
            return Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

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
#endif

#if DEBUG_SERVER
    /// <summary>The open landing, grid or Detail page at rest as Trueline screen JSON (epx from the screen's top left), or null
    /// with the reason: no Rust page, Home (not supported), or a page not built yet.</summary>
    internal static (string? Json, string Reason) Trueline()
    {
        if (Current is not { _handle: not 0 } page) return (null, "no Rust page is open");
        byte* text = null;
        nuint length = 0;
        var hr = bale_ui_trueline(page._handle, &text, &length);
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

    public void Dispose() => Close(false);

    private void Close(bool transition)
    {
        if (_handle == 0) return;
        Check("close", bale_ui_close(_handle, transition ? 1 : 0));
        _handle = 0;
        _requests = null;
        if (ReferenceEquals(Current, this)) Current = null;
        if (ReferenceEquals(_shell, this)) _shell = null;
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust UI: {what} failed 0x{unchecked((uint)hr):X8}");
    }
}
