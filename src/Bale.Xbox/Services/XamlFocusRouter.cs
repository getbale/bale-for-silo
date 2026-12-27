using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>Gives the XAML controls around a Rust page their directions. A Rust page moves its own focus.</summary>
internal static class XamlFocusRouter
{
    /// <summary>A title's page moves its own focus too, but a Back that is held on it goes on to the page before.</summary>
    internal static bool Applies(Frame frame) =>
        frame.Content is RustAppPage { ShowsTitle: false }
        || frame.Content is ShellPage { RoutesGridFocus: true };

    /// <summary>Whether the direction was taken: the key is handled then.</summary>
    internal static bool TryDirection(Frame frame, KeyRoutedEventArgs e)
    {
        if (Direction(e.Key) is not { } direction) return false;
        try
        {
            return frame.Content is ShellPage { RoutesGridFocus: true } shell && shell.RouteGridFocus(e.OriginalSource as DependencyObject, direction);
        }
        catch (Exception error)
        {
            Log.Error("Focus router", error);
            return true;
        }
    }

    /// <summary>The grid direction of a D-pad, arrow or left-stick key; null for any other key.</summary>
    internal static GridDirection? Direction(VirtualKey key) => key switch
    {
        VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft => GridDirection.Left,
        VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight => GridDirection.Right,
        VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => GridDirection.Up,
        VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => GridDirection.Down,
        _ => null,
    };

    internal static bool IsFocusable(Control control) =>
        control is { Visibility: Visibility.Visible, IsEnabled: true, IsTabStop: true };

    internal static bool Within(DependencyObject? source, DependencyObject region)
    {
        for (var node = source; node is not null; node = VisualTreeHelper.GetParent(node))
            if (ReferenceEquals(node, region)) return true;
        return false;
    }
}
