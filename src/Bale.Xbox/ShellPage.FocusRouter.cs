using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    private const string CascadeClose = "close-cascade";
    private const string CascadeContent = "cascade-to-content";
    private const string CascadeSections = "library-to-sections";
    private const string CascadeLibraries = "sections-to-library";

    // The shell owns the Home entry across tab switches, even when its inner frame replaces BrowsePage.
    internal FocusMemory HomeFocusMemory { get; private set; } = new();

    internal void NoteLandingFocusInput()
    {
        if (ContentFrame.Content is BrowsePage browse) browse.NoteHomeFocusInput();
    }

    internal bool RoutesLandingFocus => ContentFrame.Content is BrowsePage or CalendarPage or SearchPage;

    internal bool RoutesGridFocus => ContentFrame.Content is CatalogGridPage
#if DEBUG_SERVER
        or RustGridPage or RustLandingPage or RustSearchPage
#endif
        ;

    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
#if DEBUG_SERVER
        if (RustShellOwnsKeys(source)) return null;
#endif
        // The shell still owns its bar and dropdowns. The binding is an exit from the nested grid.
        var tab = new XamlFocusRouter.Binding(new("shell-tab", 1), _ => null, (_, _, _) => FocusSelectedTab());
        return ContentFrame.Content switch
        {
            CatalogGridPage grid => grid.RouteGridFocus(source, input, tab),
#if DEBUG_SERVER
            RustGridPage rust => rust.RouteFocus(source, input),
            RustSearchPage search => search.RouteFocus(source, input),
#endif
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
#if DEBUG_SERVER
        // The Rust Calendar header (rust-calendar) takes its own keys; it hands focus back through CalendarPage.
        if (calendar?.RustOwnsFocus(source) == true) return null;
        // The Rust Requests page (rust-requests) likewise.
        if ((ContentFrame.Content as RequestsPage)?.RustOwnsFocus(source) == true) return null;
#endif
        if (calendar?.RouteCalendarOverlay(source, input) is { } calendarOverlay) return calendarOverlay;
        // The reader owns directional input so its synopsis scrolls while Close holds focus.
        if (LandingSynopsisReader.IsOpen && input.Key != FocusInput.Back) return null;
        var tabs = _tabs.Select(ButtonFor).OfType<Control>();
        var topBar = XamlFocusRouter.Controls(FocusMap.TopBar, [.. tabs, AvatarButton],
            selected: CurrentTabButton);
#if DEBUG_SERVER
        // Under rust-shell the bar's keys are the model's, and entering the bar goes through it.
        if (RustShellOwnsKeys(source)) return null;
        if (RustShellKeys) topBar = ShellRouterBar();
#endif
        var menuAnchor = FocusManager.GetFocusedElement() as Control;
        var canEnterMenu = ReferenceEquals(menuAnchor, AvatarButton) ||
            menuAnchor?.DataContext is TabView { LibraryTab.Libraries.Count: > 0 } or TabView { Page: "foryou" };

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

        map = map with
        {
            MenuAnchorItem = canEnterMenu ? topBar.Locate(source) : null,
            Overlay = overlay is null ? null : new FocusOverlay(overlay.Zone, captures),
        };
        var result = XamlFocusRouter.Apply(map, bindings, source, input, overlay,
            closeOverlay: () => { if (!CardMenuHost.CloseActive()) OnBack(); },
            enterMenu: () => OpenTopBarMenu(menuAnchor),
            onDirection: cancelPendingFocus,
            namedEdge: RouteCascadeEdge);
        if (result?.Kind == FocusRouteKind.Home && _rootTabs.Count > 0)
        {
            Select(HomeTab);
            FocusHomeTab();
        }
        // Calendar and Search also consume directions while focus is on a non-item inside their content.
        return result ?? ((calendar is not null && IsWithin(source, calendar)) || (search is not null && IsWithin(source, search))
            ? new FocusRoute(FocusRouteKind.Stop) : null);
    }

    private (XamlFocusRouter.Binding? Binding, bool Captures) RouterShellOverlay(DependencyObject? source)
    {
        if (LeavePromptHost.IsOpen) return (LeavePromptHost.RouterZone(), true);
        if (SignOutPrompt.IsOpen) return (SignOutPrompt.RouterZone(), true);
        if (ProfilePanel.Visibility == Visibility.Visible)
        {
            var profile = XamlFocusRouter.Controls("profile-menu",
                [HistoryRow, RequestsRow, SettingsRow, SwitchProfileRow, AddProfileRow, ChangeAccountRow, SignOutRow],
                layout: FocusZoneLayout.Vertical);
            return (profile, _profileMenuEntered || IsWithin(source, ProfilePanel));
        }

        if (_forYouMenu.IsOpen)
        {
            var forYou = XamlFocusRouter.Controls("for-you-menu", ForYouPanel.Rows, layout: FocusZoneLayout.Vertical);
            return (WithCascadeEdges(forYou), IsWithin(source, ForYouPanel));
        }
        if (!_libraryMenu.IsOpen) return (null, false);

        var inFlyout = IsWithin(source, LibrarySectionPanel);
        var single = SingleLibrarySections.Visibility == Visibility.Visible;
        var list = inFlyout ? LibrarySectionRows : single ? SingleLibrarySections : LibraryRows;
        var library = XamlFocusRouter.Controls("library-menu", CascadeButtons(list),
            layout: FocusZoneLayout.Vertical, focus: row =>
            {
                if (row.Focus(FocusState.Keyboard)) row.StartBringIntoView();
            });
        return (WithCascadeEdges(library, left: inFlyout ? CascadeLibraries : null,
            right: !single && !inFlyout ? CascadeSections : null),
            inFlyout || IsWithin(source, LibraryPanel));
    }

    private static XamlFocusRouter.Binding WithCascadeEdges(XamlFocusRouter.Binding binding, string? left = null, string? right = null) =>
        binding with
        {
            Zone = binding.Zone with
            {
                Up = FocusEdge.Named(CascadeClose),
                Down = FocusEdge.Named(CascadeContent),
                Left = left is null ? default : FocusEdge.Named(left),
                Right = right is null ? default : FocusEdge.Named(right),
            },
        };

    private void RouteCascadeEdge(string edge)
    {
        switch (edge)
        {
            case CascadeClose: DismissCascade(); break;
            case CascadeContent: DismissCascade(toContent: true); break;
            case CascadeSections when FocusManager.GetFocusedElement() is Control row: EnterLibraryFlyout(row); break;
            case CascadeLibraries: _cascadeAnchor?.Focus(FocusState.Keyboard); break;
        }
    }
}
