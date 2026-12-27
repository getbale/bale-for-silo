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

    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        if (RustShellOwnsKeys(source)) return null;
        // The shell still owns its bar and dropdowns. The binding is an exit from the nested grid.
        var tab = new XamlFocusRouter.Binding(new("shell-tab", 1), _ => null, (_, _, _) => FocusSelectedTab());
        return ContentFrame.Content switch
        {
            RustSearchPage search => search.RouteFocus(source, input),
            RustAppPage page => page.RouteFailure(source, input.Key),
            _ => null,
        };
    }
}
