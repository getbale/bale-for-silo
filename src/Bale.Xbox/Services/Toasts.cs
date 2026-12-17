using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox.Services;

/// <summary>Which icon a toast shows: `check` for something done, `info` otherwise.</summary>
internal enum ToastKind { Info, Done }

/// <summary>
/// The one toast (ui-components.md B.3 item 6, decision 37): a short message that needs no answer, drawn by bale_ui
/// (native/bale-ui toast.rs) in a window popup, so it outlives the page that raised it (the player leaves at once and
/// the viewer reads why on the page it returns to). Placed in the top bar's row left of its rightmost control (the
/// avatar, or Back on title pages), else on the content's top-right corner (the player, sign-in and profile pages).
/// Shown 4 s with 150 ms fades (TM-17; Rust runs the fade); a new toast replaces the one showing. Never takes focus or
/// input; Narrator reads it once as a polite live region. It never replaces a failed action's caption line under its
/// control (B.2 item 4). UI thread.
/// </summary>
internal static unsafe partial class Toasts
{
    private const string Library = "bale_ui.dll";
    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_toast_open(
        nint compositor, nint root, byte* assets, nuint length, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_toast_show(
        ulong handle, float scale, byte* json, nuint length, float* rect);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_toast_clear(ulong handle);

    // TM-17: shown 4 s between a 150 ms fade in and a 150 ms fade out (Rust animates; this only ends the state).
    private static readonly TimeSpan Lifetime = TimeSpan.FromMilliseconds(150 + 4000 + 150);

    private static Popup? _popup;
    private static Grid? _root;
    private static Border? _host;
    private static TextBlock? _live;
    private static ContainerVisual? _visual;
    private static DispatcherTimer? _timer;
    private static ulong _handle;
    private static long _serial;
    private static Shown? _shown;

    private sealed record Shown(long Id, string Title, string? Detail, ToastKind Kind, string Placement, Rect Rect);

    /// <summary>Shows a toast (replacing the one showing) and returns its id for <see cref="IsShowing"/>.</summary>
    internal static long Show(string title, string? detail = null, ToastKind kind = ToastKind.Info)
    {
        var id = ++_serial;
        if (string.IsNullOrEmpty(title)) return id;
        try
        {
            if (!Ensure()) return id;
            var bounds = Window.Current.Bounds;
            _root!.Width = bounds.Width;
            _root.Height = bounds.Height;
            var (anchor, placement) = Anchor();
            var json = Json(bounds, title, detail, kind, anchor);
            var scale = (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;
            var bytes = Encoding.UTF8.GetBytes(json);
            var rect = stackalloc float[4];
            fixed (byte* data = bytes)
                Marshal.ThrowExceptionForHR(bale_ui_toast_show(_handle, scale, data, (nuint)bytes.Length, rect));
            _shown = new Shown(id, title, string.IsNullOrEmpty(detail) ? null : detail, kind, placement,
                new Rect(rect[0], rect[1], rect[2], rect[3]));
            Announce(string.IsNullOrEmpty(detail) ? title : title + ". " + detail);
            _timer!.Stop();
            _timer.Start();
        }
        catch (Exception ex) { Log.Error("toast", ex); }
        return id;
    }

    /// <summary>Whether the toast <paramref name="id"/> from <see cref="Show"/> is still the one showing.</summary>
    internal static bool IsShowing(long id) => _shown?.Id == id;

    /// <summary>Takes the toast <paramref name="id"/> away now if it is still the one showing.</summary>
    internal static void Hide(long id)
    {
        if (IsShowing(id)) Hide();
    }

    /// <summary>The rightmost bar control and the leftmost x the toast may reach, in window epx; null: no top bar.</summary>
    private static ((Rect Control, double Limit)? Room, string Placement) Anchor()
    {
        var page = (Window.Current.Content as Frame)?.Content as Page;
        if (page is ShellPage shell && shell.ToastRoom() is { } bar) return (bar, "bar");
        if (page is not null && Controls.BackBar.ToastRoom(page) is { } back) return (back, "back");
        return (null, "corner");
    }

    private static string Json(Rect window, string title, string? detail, ToastKind kind, (Rect Control, double Limit)? room)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteNumber("width", window.Width);
            json.WriteNumber("height", window.Height);
            json.WriteString("title", title);
            if (string.IsNullOrEmpty(detail)) json.WriteNull("detail");
            else json.WriteString("detail", detail);
            json.WriteString("kind", kind == ToastKind.Done ? "done" : "info");
            json.WriteNumber("mark", ProfileAccent.Mark);
            if (room is { } r)
            {
                json.WriteStartObject("anchor");
                json.WriteStartArray("control");
                json.WriteNumberValue(Math.Round(r.Control.X, 2));
                json.WriteNumberValue(Math.Round(r.Control.Y, 2));
                json.WriteNumberValue(Math.Round(r.Control.Width, 2));
                json.WriteNumberValue(Math.Round(r.Control.Height, 2));
                json.WriteEndArray();
                json.WriteNumber("limit", Math.Round(r.Limit, 2));
                json.WriteEndObject();
            }
            else json.WriteNull("anchor");
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>The popup, its composition host and the Rust toast, made once.</summary>
    private static bool Ensure()
    {
        if (_handle != 0) return true;
        if (bale_ui_abi_version() != RustUi.ExpectedAbi)
        {
            Log.Info("toast: bale_ui ABI mismatch");
            return false;
        }
        if (_popup is null)
        {
            _host = new Border { IsHitTestVisible = false };
            // Narrator's copy: transparent, never focused, announced once per toast.
            _live = new TextBlock { Opacity = 0, IsHitTestVisible = false, IsTextScaleFactorEnabled = false };
            AutomationProperties.SetLiveSetting(_live, AutomationLiveSetting.Polite);
            _root = new Grid { IsHitTestVisible = false };
            _root.Children.Add(_live);
            _root.Children.Add(_host);
            _popup = new Popup { Child = _root, IsHitTestVisible = false, IsOpen = true };
            _timer = new DispatcherTimer { Interval = Lifetime };
            _timer.Tick += (_, _) => Hide();
        }
        var compositor = Window.Current.Compositor;
        _visual = compositor.CreateContainerVisual();
        nint nativeCompositor = 0, nativeRoot = 0;
        try
        {
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeRoot = WinRT.MarshalInspectable<object>.FromManaged(_visual);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            fixed (byte* path = assets)
                Marshal.ThrowExceptionForHR(bale_ui_toast_open(nativeCompositor, nativeRoot, path, (nuint)assets.Length, &handle));
            _handle = handle;
            ElementCompositionPreview.SetElementChildVisual(_host!, _visual);
            return true;
        }
        finally
        {
            if (nativeRoot != 0) Marshal.Release(nativeRoot);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
    }

    private static void Announce(string text)
    {
        if (_live is null) return;
        _live.Text = text;
        var peer = FrameworkElementAutomationPeer.FromElement(_live) ?? FrameworkElementAutomationPeer.CreatePeerForElement(_live);
        peer?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }

    private static void Hide()
    {
        try
        {
            _timer?.Stop();
            _shown = null;
            if (_live is not null) _live.Text = string.Empty;
            if (_handle != 0) bale_ui_toast_clear(_handle);
        }
        catch (Exception ex) { Log.Error("toast", ex); }
    }

#if DEBUG_SERVER
    /// <summary>`rust-ui stats`: the toast showing, its place and how it was placed.</summary>
    internal static string DebugLine()
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartObject("toast");
            json.WriteString("renderer", _handle != 0 ? "rust" : "none");
            json.WriteBoolean("shown", _shown is not null);
            if (_shown is { } shown)
            {
                json.WriteString("title", shown.Title);
                json.WriteBoolean("detail", shown.Detail is not null);
                json.WriteString("kind", shown.Kind == ToastKind.Done ? "done" : "info");
                json.WriteString("placement", shown.Placement);
                json.WriteStartArray("rect");
                json.WriteNumberValue(Math.Round(shown.Rect.X, 2));
                json.WriteNumberValue(Math.Round(shown.Rect.Y, 2));
                json.WriteNumberValue(Math.Round(shown.Rect.Width, 2));
                json.WriteNumberValue(Math.Round(shown.Rect.Height, 2));
                json.WriteEndArray();
            }
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return "\n" + Encoding.UTF8.GetString(stream.ToArray());
    }
#endif
}
