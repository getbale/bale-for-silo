using Bale.Core.Native;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>The element over the film that the player's face draws in, and that has the keyboard focus for it.</summary>
public sealed partial class PlayerPage
{
    private RustGridHost? _faceHost;
    private ContainerVisual? _faceContainer;
    private RustUi? _faceLayer;
    /// <summary>A newer wish for the focus ends the tries for the one before.</summary>
    private int _focusAsked;

#if DEBUG_SERVER
    internal static bool ForcePlayerFailure { get; set; }
#endif

    private static float FacePixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    PlayerLayer IPlayerFaceHost.OpenLayer()
    {
#if DEBUG_SERVER
        if (ForcePlayerFailure) return PlayerLayer.Failed;
#endif
        // Another page's drawing took the place of one that was open.
        TakeFaceLayerDown();
        if (_face is not { } face) return PlayerLayer.Failed;
        if (VideoHost.Parent is not Panel parent || parent.ActualWidth < 1 || parent.ActualHeight < 1) return PlayerLayer.NoRoom;
        var host = _faceHost ??= MakeFaceHost(parent);
        var compositor = Window.Current.Compositor;
        _faceContainer = compositor.CreateContainerVisual();
        _faceLayer = RustUi.OpenPlayer(face.Id, compositor, _faceContainer, (float)parent.ActualWidth, (float)parent.ActualHeight, FacePixelScale);
        if (_faceLayer is null)
        {
            TakeFaceLayerDown();
            return PlayerLayer.Failed;
        }
        ElementCompositionPreview.SetElementChildVisual(host, _faceContainer);
        return PlayerLayer.Open;
    }

    void IPlayerFaceHost.CloseLayer()
    {
        TakeFaceLayerDown();
        _faceHost?.Clear();
    }

    private void TakeFaceLayerDown()
    {
        if (_faceHost is { } host) ElementCompositionPreview.SetElementChildVisual(host, null);
        _faceLayer?.Dispose();
        _faceLayer = null;
        _faceContainer?.Dispose();
        _faceContainer = null;
    }

    private RustGridHost MakeFaceHost(Panel parent)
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
        host.SizeChanged += (_, e) => _face?.Resize(e.NewSize.Width, e.NewSize.Height, FacePixelScale);
        host.KeyDown += (_, e) => FaceKey(e, isDown: true);
        host.KeyUp += (_, e) => FaceKey(e, isDown: false);
        host.GotFocus += (_, _) => _face?.Tell(PlayerNews.HostFocusCame);
        host.LostFocus += (_, _) => _face?.Tell(PlayerNews.HostFocusLeft);
        parent.Children.Add(host);
        return host;
    }

    private void FaceKey(KeyRoutedEventArgs e, bool isDown)
    {
        var isFirst = isDown && !e.KeyStatus.WasKeyDown;
        var isTaken = _face?.KeyInLayer((int)e.Key, (int)e.OriginalKey, isDown, isFirst) == true;
#if DEBUG_SERVER
        // navlog "key": what reached the controls, and whether they took it.
        if (isFirst || !isDown)
            DebugNavigationHistory.Shared.Add("key", $"player controls {e.OriginalKey} {(isDown ? "down" : "up")} taken={isTaken}");
#endif
        if (isTaken) e.Handled = true;
    }

    private void ShowFaceHost(bool isShown)
    {
        if (_faceHost is { } host) host.Visibility = isShown ? Visibility.Visible : Visibility.Collapsed;
    }

    private void LetFaceHostFocus(bool takesFocus)
    {
        if (_faceHost is { } host) host.IsTabStop = takesFocus;
    }

    /// <summary>An element that has only just come up can take the focus after its next layout.</summary>
    private void FocusFaceHost()
    {
        var asked = ++_focusAsked;
        if (_faceHost is { } host) FocusRetry.Until(host, () => asked != _focusAsked || host.Focus(FocusState.Keyboard));
    }

    private void FocusPage()
    {
        ++_focusAsked;
        Focus(FocusState.Programmatic);
    }
}
