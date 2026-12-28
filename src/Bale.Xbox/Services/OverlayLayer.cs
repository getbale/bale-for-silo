using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.Graphics.Display;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox.Services;

/// <summary>
/// The place in the window of what lies over every page, the player too: the toast, the pages' and the cards' menus
/// (ui-components.md B.3), and the dialogs (B.4). What they say, do and draw is Rust's (native/bale-app/src/overlays, run by
/// native/bale-native/src/app_abi/overlays.rs); a page of Rust's asks it itself, and the player asks through <see cref="Ask"/>.
/// The keys come by way of the window (PagesWindow.Focus.cs); the focus is in OverlayLayer.Focus.cs, the questions in
/// OverlayLayer.Questions.cs. UI thread.
/// </summary>
internal static unsafe partial class OverlayLayer
{
    private const string Library = "bale_native";
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_overlays_open(
        nint compositor, nint container, byte* assets, nuint length, delegate* unmanaged<byte*, nuint, void> tells);
    [DllImport(Library, ExactSpelling = true)] private static extern long bale_app_overlays_ask(byte* json, nuint length);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_overlays_describe(byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
#endif

    private static bool _isOpen;
    private static PagesElement? _element;
    private static Border? _drawn;
    private static TextBlock? _live;

    /// <summary>The place itself, for the front of the window. Nothing in it takes the focus or a pointer.</summary>
    /// <param name="element">Has the keys and the focus of what is drawn there too.</param>
    internal static FrameworkElement Create(PagesElement element)
    {
        _element = element;
        _drawn = new Border();
        // Narrator's copy of a toast or of a card menu's status line: transparent, never focused, announced once.
        _live = new TextBlock { Opacity = 0, IsTextScaleFactorEnabled = false };
        var place = new Grid { IsHitTestVisible = false };
        place.Children.Add(_live);
        place.Children.Add(_drawn);
        return place;
    }

    /// <summary>Once, before the first page, with a DLL that fits.</summary>
    internal static void Open()
    {
        if (_isOpen || _drawn is null) return;
        try { _isOpen = GiveRustItsPlace(_drawn); }
        catch (Exception ex) { Log.Error("over the pages", ex); }
    }

    private static bool GiveRustItsPlace(UIElement drawn)
    {
        var compositor = Window.Current.Compositor;
        var container = compositor.CreateContainerVisual();
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = RustUi.AssetsPath();
            fixed (byte* path = assets)
                Marshal.ThrowExceptionForHR(bale_app_overlays_open(nativeCompositor, nativeContainer, path, (nuint)assets.Length, &OnTold));
            ElementCompositionPreview.SetElementChildVisual(drawn, container);
            return true;
        }
        finally
        {
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
    }

    /// <summary>Asks or tells the layer something (<see cref="OverlayAsk"/>); 0 when there is no answer, or no layer.</summary>
    internal static long Ask(byte[] ask)
    {
        if (!_isOpen) return 0;
        long answer;
        fixed (byte* json = ask) answer = bale_app_overlays_ask(json, (nuint)ask.Length);
        if (answer >= 0) return answer;
        Log.Info($"over the pages: not understood 0x{unchecked((uint)answer):X8}");
        return 0;
    }

    // ---- What the layer tells the host (host.rs's Tell). It comes inside a call to the DLL, which it may call in turn.

    [UnmanagedCallersOnly]
    private static void OnTold(byte* text, nuint length)
    {
        try
        {
            var reader = new Utf8JsonReader(new ReadOnlySpan<byte>(text, checked((int)length)));
            OnTold(JsonElement.ParseValue(ref reader));
        }
        catch (Exception ex)
        {
            // An exception must not cross into Rust.
            Log.Error("over the pages", ex);
        }
    }

    private static void OnTold(JsonElement told)
    {
        switch (told.GetProperty("tell").GetString())
        {
            case "look":
                var bounds = Window.Current.Bounds;
                Ask(OverlayAsk.Window(bounds.Width, bounds.Height, DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel));
                Ask(OverlayAsk.Accent(ProfileAccent.Mark));
                break;
            case "announce":
                Announce(told.GetProperty("text").GetString()!, told.GetProperty("is_urgent").GetBoolean());
                break;
            case "take_focus":
                TakeFocus(told.GetProperty("name").GetString()!);
                break;
            case "give_focus_back":
                GiveFocusBack();
                break;
            case "closed":
                LeaveFocus();
                break;
            case "focused":
                _element!.Layer.FocusChanged(told.GetProperty("index").GetInt32(), told.GetProperty("name").GetString()!);
                break;
            case "answer":
                Answered(told.GetProperty("number").GetInt64(), told.GetProperty("answer").GetString() == "confirmed");
                break;
            case "make_code":
                Ask(OverlayAsk.Code(told.GetProperty("number").GetInt64(), QrCode(told.GetProperty("address").GetString()!)));
                break;
            case "open_link":
                _ = OpenLinkAsync(told.GetProperty("number").GetInt64(), told.GetProperty("address").GetString()!);
                break;
        }
    }

    private static void Announce(string text, bool isUrgent)
    {
        if (_live is null) return;
        AutomationProperties.SetLiveSetting(_live, isUrgent ? AutomationLiveSetting.Assertive : AutomationLiveSetting.Polite);
        _live.Text = text;
        if (text.Length == 0) return;
        var peer = FrameworkElementAutomationPeer.FromElement(_live) ?? FrameworkElementAutomationPeer.CreatePeerForElement(_live);
        peer?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }

#if DEBUG_SERVER
    /// <summary>`rust-ui stats`: the open menu, the toast with its place and how it was placed, and a card menu's status line.</summary>
    internal static string DebugLines()
    {
        if (DebugDescribe() is not { } shown) return string.Empty;
        var failure = shown.GetProperty("last_menu_failure").GetString() is { } why ? "\nPanel last open failure: " + why : string.Empty;
        var menu = shown.GetProperty("menu") is { ValueKind: JsonValueKind.Object } open ? "\nPanel: " + open.GetRawText() : string.Empty;
        var status = shown.GetProperty("card_status") is { ValueKind: JsonValueKind.Object } line ? $"\n{{\"card_status\":{line.GetRawText()}}}" : string.Empty;
        return $"{failure}{menu}\n{{\"toast\":{shown.GetProperty("toast").GetRawText()}}}{status}";
    }

    /// <summary>What the layer shows, as JSON; null when it can't say.</summary>
    internal static JsonElement? DebugDescribe()
    {
        byte* text = null;
        nuint length = 0;
        if (bale_app_overlays_describe(&text, &length) != 0) return null;
        try
        {
            var reader = new Utf8JsonReader(new ReadOnlySpan<byte>(text, checked((int)length)));
            return JsonElement.ParseValue(ref reader);
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }
#endif
}
