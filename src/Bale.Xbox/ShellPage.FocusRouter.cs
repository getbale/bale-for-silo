using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    /// <summary>Where the page on screen shows what lies over the shell's bar too.</summary>
    internal Panel PageOverlay => PageOverlayHost;

    internal bool RoutesGridFocus => ContentFrame.Content is RustAppPage or RustLandingPage or RustSearchPage;

    /// <summary>Whether the page took the direction. The bar and its menus keep theirs.</summary>
    internal bool RouteGridFocus(DependencyObject? source, GridDirection direction) =>
        !RustShellOwnsKeys(source) && ContentFrame.Content switch
        {
            RustSearchPage search => search.RouteFocus(source, direction),
            RustAppPage page => page.RouteFailure(source, direction),
            _ => false,
        };
}
