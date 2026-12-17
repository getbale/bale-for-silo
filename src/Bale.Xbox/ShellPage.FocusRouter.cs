using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    // The shell owns the Home entry across tab switches, even when its inner frame replaces BrowsePage.
    internal FocusMemory HomeFocusMemory { get; private set; } = new();

    internal void NoteLandingFocusInput()
    {
        if (ContentFrame.Content is BrowsePage browse) browse.NoteHomeFocusInput();
    }

    internal bool RoutesLandingFocus => ContentFrame.Content is BrowsePage or CalendarPage or SearchPage;

    internal bool RoutesGridFocus => ContentFrame.Content is CatalogGridPage
        or RustGridPage or RustLandingPage or RustSearchPage
        ;

    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        if (RustShellOwnsKeys(source)) return null;
        // The shell still owns its bar and dropdowns. The binding is an exit from the nested grid.
        var tab = new XamlFocusRouter.Binding(new("shell-tab", 1), _ => null, (_, _, _) => FocusSelectedTab());
        return ContentFrame.Content switch
        {
            CatalogGridPage grid => grid.RouteGridFocus(source, input, tab),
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
        var browse = ContentFrame.Content as BrowsePage;
        var calendar = ContentFrame.Content as CalendarPage;
        var search = ContentFrame.Content as SearchPage;
        // The Rust Calendar header (rust-calendar) takes its own keys; it hands focus back through CalendarPage.
        if (calendar?.RustOwnsFocus(source) == true) return null;
        // The Rust Requests page (rust-requests) likewise.
        if ((ContentFrame.Content as RequestsPage)?.RustOwnsFocus(source) == true) return null;
        if (calendar?.RouteCalendarOverlay(source, input) is { } calendarOverlay) return calendarOverlay;
        // The reader owns directional input so its synopsis scrolls while Close holds focus.
        if (LandingSynopsisReader.IsOpen && input.Key != FocusInput.Back) return null;
        // The bar's keys are the shell model's, and entering the bar goes through it (nothing while the Rust bar is down).
        if (RustShellOwnsKeys(source)) return null;
        var topBar = ShellRouterBar();

        var overlay = browse?.RouterCardOverlay ?? calendar?.RouterCardOverlay ?? search?.RouterCardOverlay;
        var captures = true;
        if (overlay is null) (overlay, captures) = RouterShellOverlay(source);

        FocusMap map;
        IReadOnlyList<XamlFocusRouter.Binding> bindings;
        Action cancelPendingFocus;
        if (browse is not null)
        {
            var rows = browse.RouterRows(source).ToArray();
            bindings = (XamlFocusRouter.Binding[])[topBar, .. rows];
            map = FocusMap.Landing(topBar.Zone, rows.Select(binding => binding.Zone), browse.RouterIsHome) with
            {
                RememberedContent = browse.RouterRememberedContent,
            };
            cancelPendingFocus = browse.RouterCancelPendingFocus;
        }
        else if (calendar is not null)
        {
            if (overlay is null && input.Key == FocusInput.Down && calendar.TryEnterPendingDay(source))
                return new(FocusRouteKind.Stop);
            (map, bindings) = calendar.RouterMap(topBar, source);
            cancelPendingFocus = calendar.RouterCancelPendingFocus;
            if (input.Key == FocusInput.Back) cancelPendingFocus();
        }
        else if (search is not null)
        {
            // The query box's caret owns Left/Right until Right reaches the end of the text.
            if (overlay is null && search.RouterLeavesToTextBox(source, input)) return null;
            (map, bindings) = search.RouterMap(topBar, source);
            cancelPendingFocus = search.RouterCancelPendingFocus;
        }
        else return null;

        // The bar's menus open from the shell model's keys, never from a page's focus map.
        map = map with
        {
            MenuAnchorItem = null,
            Overlay = overlay is null ? null : new FocusOverlay(overlay.Zone, captures),
        };
        var result = XamlFocusRouter.Apply(map, bindings, source, input, overlay,
            closeOverlay: () => { if (!CardMenuHost.CloseActive()) OnBack(); },
            onDirection: cancelPendingFocus);
        if (result?.Kind == FocusRouteKind.Home && _rootTabs.Count > 0)
        {
            Select(HomeTab);
            FocusHomeTab();
        }
        // Calendar and Search also consume directions while focus is on a non-item inside their content.
        return result ?? ((calendar is not null && IsWithin(source, calendar)) || (search is not null && IsWithin(source, search))
            ? new FocusRoute(FocusRouteKind.Stop) : null);
    }

    /// <summary>The shell's own dialogs over a page (its menus take keys through the shell model, not the router).</summary>
    private (XamlFocusRouter.Binding? Binding, bool Captures) RouterShellOverlay(DependencyObject? source)
    {
        if (LeavePromptHost.IsOpen) return (LeavePromptHost.RouterZone(), true);
        if (SignOutPrompt.IsOpen) return (SignOutPrompt.RouterZone(), true);
        return (null, false);
    }
}
