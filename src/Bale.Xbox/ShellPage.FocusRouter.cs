using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    internal bool RoutesLandingFocus => ContentFrame.Content is CalendarPage;

    internal bool RoutesGridFocus => ContentFrame.Content is RustGridPage or RustLandingPage or RustSearchPage;

    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        if (RustShellOwnsKeys(source)) return null;
        // The shell still owns its bar and dropdowns. The binding is an exit from the nested grid.
        var tab = new XamlFocusRouter.Binding(new("shell-tab", 1), _ => null, (_, _, _) => FocusSelectedTab());
        return ContentFrame.Content switch
        {
            RustGridPage rust => rust.RouteFocus(source, input),
            RustSearchPage search => search.RouteFocus(source, input),
            _ => null,
        };
    }

    internal Grid CalendarOverlayLayer => CalendarOverlayHost;

    internal bool RouteCalendarShoulder(int direction) =>
        ContentFrame.Content is CalendarPage calendar && calendar.RouteShoulder(direction);

    internal FocusRoute? RouteLandingFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        var calendar = ContentFrame.Content as CalendarPage;
        // The Rust Calendar takes its own keys; it hands focus back through CalendarPage.
        if (calendar?.RustOwnsFocus(source) == true) return null;
        // The Rust Requests page likewise.
        if ((ContentFrame.Content as RequestsPage)?.RustOwnsFocus(source) == true) return null;
        if (calendar?.RouteCalendarOverlay(source, input) is { } calendarOverlay) return calendarOverlay;
        // The reader owns directional input so its synopsis scrolls while Close holds focus.
        if (LandingSynopsisReader.IsOpen && input.Key != FocusInput.Back) return null;
        // The bar's keys are the shell model's, and entering the bar goes through it (nothing while the Rust bar is down).
        if (RustShellOwnsKeys(source)) return null;
        if (calendar is null) return null;

        var (overlay, captures) = RouterShellOverlay(source);
        if (overlay is not null)
        {
            var map = new FocusMap([], FocusBackDestination.Home) { Overlay = new FocusOverlay(overlay.Zone, captures) };
            return XamlFocusRouter.Apply(map, Array.Empty<XamlFocusRouter.Binding>(), source, input, overlay,
                closeOverlay: () => { if (!CardMenuHost.CloseActive()) OnBack(); });
        }
        // The failure state (ST-6): Up leaves for the bar, Back is the shell's, the rest stays on Retry.
        if (calendar.FailureOwnsFocus(source))
        {
            if (input.Key == FocusInput.Back) return null;
            if (input.Key == FocusInput.Up) FocusSelectedTab();
            return new(FocusRouteKind.Stop);
        }
        // Calendar consumes directions while focus is anywhere else inside it.
        return IsWithin(source, calendar) ? new FocusRoute(FocusRouteKind.Stop) : null;
    }

    /// <summary>The shell's own dialogs over a page (its menus take keys through the shell model, not the router).</summary>
    private (XamlFocusRouter.Binding? Binding, bool Captures) RouterShellOverlay(DependencyObject? source)
    {
        if (LeavePromptHost.IsOpen) return (LeavePromptHost.RouterZone(), true);
        if (SignOutPrompt.IsOpen) return (SignOutPrompt.RouterZone(), true);
        return (null, false);
    }
}
