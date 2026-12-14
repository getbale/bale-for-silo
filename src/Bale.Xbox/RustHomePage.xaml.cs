#if DEBUG_SERVER
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Bale's Home page drawn by native/bale-ui inside a XAML page, with invented content: the debug command `rust-home`
/// (docs/debug-tools.md). One focusable element fills the page; Rust gets its keys and draws in its child visual.
/// </summary>
public sealed partial class RustHomePage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private ContainerVisual? _container;

    UIElement IRustSurface.RustHost => Host;

    Visual? IRustSurface.RustVisual => _container;
    private DebugRustUi? _rust;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;

    public RustHomePage()
    {
        InitializeComponent();
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
        Host.SizeChanged += OnHostSizeChanged;
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    internal bool DebugIsOpen => _rust is not null;

    public void RestoreFocus() => Host.Focus(FocusState.Programmatic);

    public bool OnBack()
    {
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        if (_leaving || _rust is null) return false;
        // A Back that came without a key, such as a TV remote's.
        return _rust.Key(VirtualKey.Escape, down: true, repeat: false) == DebugRustUi.KeyReply.Handled;
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is not null) return;
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = DebugRustUi.Open(compositor, _container, (float)Host.ActualWidth, (float)Host.ActualHeight, PixelScale);
        ElementCompositionPreview.SetElementChildVisual(Host, _container);
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        RestoreFocus();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
    }

    private void OnHostSizeChanged(object sender, SizeChangedEventArgs e) =>
        _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        _leaving = false;
        // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // Nothing of Bale's is above this page.
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack), by way of OnBack.
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        // A press that leaves belongs to Bale to its end.
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
#endif
