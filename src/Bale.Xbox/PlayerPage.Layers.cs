using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>The elements over the film: the one that the controls are drawn in, which has the keyboard focus for them, and the error's.</summary>
public sealed partial class PlayerPage
{
    private RustGridHost? _controls;
    private ContainerVisual? _controlsVisual;
    private RustUi? _layer;
    private Grid? _errorHost;
    private ContainerVisual? _errorVisual;
    /// <summary>With which it was drawn last.</summary>
    private (double Width, double Height, float Scale) _errorSize;

#if DEBUG_SERVER
    internal static bool ForcePlayerFailure { get; set; }
#endif

    // ---- The controls

    private PlayerLayer OpenLayer()
    {
#if DEBUG_SERVER
        if (ForcePlayerFailure) return PlayerLayer.Failed;
#endif
        // Another page's drawing took the place of one that was open.
        TakeLayerDown();
        if (_player is not { } player) return PlayerLayer.Failed;
        if (VideoHost.Parent is not Panel parent || parent.ActualWidth < 1 || parent.ActualHeight < 1) return PlayerLayer.NoRoom;
        var host = _controls ??= MakeControls(parent);
        var compositor = Window.Current.Compositor;
        _controlsVisual = compositor.CreateContainerVisual();
        _layer = RustUi.OpenPlayer(player.Id, compositor, _controlsVisual, (float)parent.ActualWidth, (float)parent.ActualHeight, PixelScale);
        if (_layer is null)
        {
            TakeLayerDown();
            return PlayerLayer.Failed;
        }
        ElementCompositionPreview.SetElementChildVisual(host, _controlsVisual);
        return PlayerLayer.Open;
    }

    private void CloseLayer()
    {
        TakeLayerDown();
        _controls?.Clear();
    }

    private void TakeLayerDown()
    {
        if (_controls is { } host) ElementCompositionPreview.SetElementChildVisual(host, null);
        _layer?.Dispose();
        _layer = null;
        _controlsVisual?.Dispose();
        _controlsVisual = null;
    }

    private RustGridHost MakeControls(Panel parent)
    {
        var host = new RustGridHost
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            Visibility = Visibility.Collapsed,
            IsTabStop = false,
            UseSystemFocusVisuals = false,
            XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
            Title = "Player controls",
        };
        host.SizeChanged += (_, e) => _player?.ResizeControls(e.NewSize.Width, e.NewSize.Height, PixelScale);
        host.KeyDown += (_, e) => ControlsKey(e, isDown: true);
        host.KeyUp += (_, e) => ControlsKey(e, isDown: false);
        host.GotFocus += (_, _) => _player?.ControlsFocused(true);
        host.LostFocus += (_, _) => _player?.ControlsFocused(false);
        parent.Children.Add(host);
        return host;
    }

    private void ControlsKey(KeyRoutedEventArgs e, bool isDown)
    {
        var isFirst = isDown && !e.KeyStatus.WasKeyDown;
        var isTaken = _player?.KeyInLayer((int)e.Key, (int)e.OriginalKey, isDown, isFirst) == true;
#if DEBUG_SERVER
        // navlog "key": what reached the controls, and whether they took it.
        if (isFirst || !isDown)
            DebugNavigationHistory.Shared.Add("key", $"player controls {e.OriginalKey} {(isDown ? "down" : "up")} taken={isTaken}");
#endif
        if (isTaken) e.Handled = true;
    }

    private void ShowControls(bool isShown)
    {
        if (_controls is { } host) host.Visibility = isShown ? Visibility.Visible : Visibility.Collapsed;
    }

    private void LetControlsFocus(bool takesFocus)
    {
        if (_controls is { } host) host.IsTabStop = takesFocus;
    }

    /// <summary>An element that has only just come up can take the focus after its next layout.</summary>
    private void FocusControls()
    {
        var asked = ++_focusAsked;
        if (_controls is { } host) FocusRetry.Until(host, () => asked != _focusAsked || host.Focus(FocusState.Keyboard));
    }

    private void FocusPage()
    {
        ++_focusAsked;
        Focus(FocusState.Programmatic);
    }

    // ---- The error

    /// <summary>It is there even when nothing of the controls can be drawn, and the page has the keys for it.</summary>
    private void OpenError()
    {
        CloseError();
        if (_player is not { } player || SubtitleLayer.Parent is not Panel parent) return;
        var host = _errorHost = new Grid { IsHitTestVisible = false };
        Canvas.SetZIndex(host, 1);
        var compositor = Window.Current.Compositor;
        _errorVisual = compositor.CreateContainerVisual();
        ElementCompositionPreview.SetElementChildVisual(host, _errorVisual);
        nint nativeCompositor = 0, nativeVisual = 0;
        try
        {
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeVisual = WinRT.MarshalInspectable<object>.FromManaged(_errorVisual);
            player.OpenError(nativeCompositor, nativeVisual, Encoding.UTF8.GetString(RustUi.AssetsPath()));
        }
        finally
        {
            if (nativeVisual != 0) Marshal.Release(nativeVisual);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
        _errorSize = default;
        SubtitleLayer.LayoutUpdated += DrawError;
        parent.Children.Insert(parent.Children.IndexOf(SubtitleLayer) + 1, host);
    }

    /// <summary>The error is drawn once its place has a size, and again when that or the display's scale is another one.</summary>
    private void DrawError(object? sender, object e)
    {
        if (_errorHost is not { ActualWidth: > 0, ActualHeight: > 0 } host) return;
        var size = (host.ActualWidth, host.ActualHeight, PixelScale);
        if (size == _errorSize) return;
        _errorSize = size;
        _player?.ResizeError(_errorSize.Width, _errorSize.Height, _errorSize.Scale);
    }

    private void CloseError()
    {
        SubtitleLayer.LayoutUpdated -= DrawError;
        if (_errorHost is { } host)
        {
            ElementCompositionPreview.SetElementChildVisual(host, null);
            (host.Parent as Panel)?.Children.Remove(host);
        }
        _errorHost = null;
        _errorVisual?.Dispose();
        _errorVisual = null;
    }
}
