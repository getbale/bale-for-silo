using System.Runtime.InteropServices;
using System.Text;
using Bale.Core;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// The place in the window of everything that Rust draws: the pages, the shell's bar and what is open over them. What is on screen,
/// what follows it and how one fades into another is Rust's (native/bale-app/src/navigation and window, run by
/// native/bale-native/src/app_abi/window). This gives it one element, with the keys, the focus and Narrator (PagesWindow.Focus.cs),
/// and does what it asks for: calls (.Calls.cs), a page's requests (<see cref="HostedPage"/>) and the player, which is
/// the only page that is XAML's (.Player.cs). UI thread.
/// </summary>
internal static unsafe partial class PagesWindow
{
    private const string Library = "bale_native";
    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<byte*, nuint, void> asks);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_tell(byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_back();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_size(float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_power(int isOn);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_foreground(int isOn);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_colours(uint highlight, uint backdrop);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_open_again();

    // From the back to the front.
    private const int ElementLayer = 1, PlayerLayer = 2, FailureLayer = 3, OverlaysLayer = 4;

    private static Grid? _root;
    private static PagesElement? _element;
    private static ContainerVisual? _pages;
    private static bool _isOpen;
    private static bool _hasStarted;
    private static bool _isForeground = true;

    /// <summary>Everything that the window shows.</summary>
    internal static FrameworkElement Root => _root!;

    /// <summary>Once, at the first launch: what the window shows from now on. Nothing is in it before <see cref="Start"/>.</summary>
    internal static FrameworkElement Create()
    {
        _root = new Grid { Background = LayoutV2.Surface };
        // Arrow keys move focus like the d-pad everywhere; without root keyboard XY navigation, a panel that has it traps them.
        _root.XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Enabled;
        _element = CreateElement();
        Put(_element, ElementLayer);
        Put(OverlayLayer.Create(_element), OverlaysLayer);
        _root.SizeChanged += (_, _) => OnSize();
        RustUi.AccentChanged += TellColours;
        RustUi.HookAccent();
        return _root;
    }

    private static void Put(FrameworkElement element, int layer)
    {
        Canvas.SetZIndex(element, layer);
        _root!.Children.Add(element);
    }

    /// <summary>Opens the first page, once the window has a size.</summary>
    internal static void Start()
    {
        if (_hasStarted) return;
        _hasStarted = true;
        var bounds = Window.Current.Bounds;
        if (bounds.Width >= 1 && bounds.Height >= 1) OpenFirst();
    }

    private static void OnSize()
    {
        if (_isOpen)
        {
            var (width, height) = Size;
            Check("size", bale_app_window_size(width, height, PixelScale));
        }
        else if (_hasStarted && _failure is null) OpenFirst();
    }

    /// <summary>The window's, before it is laid out too.</summary>
    private static (float Width, float Height) Size => _root is { ActualWidth: >= 1, ActualHeight: >= 1 } root
        ? ((float)root.ActualWidth, (float)root.ActualHeight)
        : ((float)Window.Current.Bounds.Width, (float)Window.Current.Bounds.Height);

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private static void OpenFirst()
    {
        _isOpen = TryOpen();
        if (!_isOpen)
        {
            ShowFailure();
            return;
        }
        OverlayLayer.Open();
        Tell(WindowEvent.Start());
    }

    /// <summary>Gives Rust its place. False (and logged) when it can't draw there.</summary>
    private static bool TryOpen()
    {
        nint compositor = 0, container = 0;
        try
        {
            var abi = bale_ui_abi_version();
            if (abi != RustUi.ExpectedAbi)
            {
                Log.Info($"the window: bale_ui ABI {abi}, expected {RustUi.ExpectedAbi}");
                return false;
            }
            _pages ??= Window.Current.Compositor.CreateContainerVisual();
            // References for this call only: Rust adds its own for what it keeps.
            compositor = WinRT.MarshalInspectable<object>.FromManaged(Window.Current.Compositor);
            container = WinRT.MarshalInspectable<object>.FromManaged(_pages);
            var (width, height) = Size;
            var assets = RustUi.AssetsPath();
            fixed (byte* path = assets)
                Marshal.ThrowExceptionForHR(bale_app_window_open(compositor, container, width, height, PixelScale, path, (nuint)assets.Length, &OnAsk));
            ElementCompositionPreview.SetElementChildVisual(_element!, _pages);
            return true;
        }
        catch (Exception ex)
        {
            // Also a missing DLL: not every debug build packages it.
            Log.Error("the window", ex);
            return false;
        }
        finally
        {
            if (container != 0) Marshal.Release(container);
            if (compositor != 0) Marshal.Release(compositor);
        }
    }

    // ---- What the window hears

    /// <summary>Something happened that the way between the pages follows.</summary>
    /// <param name="happened"><see cref="WindowEvent"/>.</param>
    internal static void Tell(byte[] happened)
    {
        if (!_isOpen) return;
        fixed (byte* json = happened) Check("event", bale_app_window_tell(json, (nuint)happened.Length));
    }

    /// <summary>Back, wherever it comes from. False: nothing has a use for it, and Bale is to close.</summary>
    internal static bool GoBack() => _isOpen && bale_app_window_back() != 0;

    /// <summary>The app is being suspended, or it is back.</summary>
    internal static void TellPower(bool isOn)
    {
        if (_isOpen) bale_app_window_power(isOn ? 1 : 0);
    }

    /// <summary>MainTvActivity.kt looks for the server only while the app is in the foreground.</summary>
    internal static void SetForeground(bool isForeground)
    {
        if (_isForeground == isForeground) return;
        _isForeground = isForeground;
        if (!isForeground) Tell(WindowEvent.LeftForeground());
        AppSession.SetOnScreen(isForeground);
    }

    /// <summary>The app leaves the foreground, where nothing is animated any more, or it is there again.</summary>
    internal static void TellForeground(bool isOn)
    {
        if (_isOpen) bale_app_window_foreground(isOn ? 1 : 0);
    }

    // ---- Colours

    /// <summary>
    /// The viewer's accent (ProfileAccent: Settings › Appearance › Accent colour) or high contrast's system colour (ui-tokens "Xbox
    /// high contrast on") is another one: also for what is on screen.
    /// </summary>
    private static void TellColours()
    {
        if (_isOpen) bale_app_window_colours(RustUi.AccentArgb(), ProfileAccent.Backdrop);
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"the window: {what} failed 0x{unchecked((uint)hr):X8}");
    }
}
