using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Profiles;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Skyline's root shell: the persistent top bar over whichever root screen is selected.
/// Search, Home, library types and the trailing destinations share a centered icon group (B.7), drawn by native/bale-ui
/// with its menus; the bar's keys run in bale_core's shell model (ShellPage.RustKeys.cs).
/// </summary>
public sealed partial class ShellPage : Page, IBackHandler, IRestoresFocus, ILeaveHost
{
    private readonly List<TabView> _tabs = new();
    private readonly TabView _searchTab = new("Search", null, "search");
    private TabView HomeTab => _rootTabs[0];
    private TabView? CurrentTab => _searchSelected ? _searchTab : _selected;
    // Home, every library type tab the profile can see, For You and Calendar. The bar shows them less an opt-in tab that is
    // off (ShowRootTabs); the instances stay across a re-filter, so the selection survives it.
    private readonly List<TabView> _rootTabs = new();
    private bool? _audiobooksShown;
    private bool _tabsRefiltered;
    private TabView? _selected;
    private bool _searchSelected;
    private bool _settingsReturnHome;
    /// <summary>The tab whose Library or For You menu is open.</summary>
    private TabView? _panelTab;
    private bool _libraryMenuOpen;
    private bool _forYouMenuOpen;
    private bool _profileMenuOpen;

    public ShellPage()
    {
        InitializeComponent();
        GettingFocus += (_, args) =>
        {
            try
            {
                if (ContentFrame.Content is BrowsePage browse) browse.GuardStoredHomeFocus(args);
            }
            catch (Exception ex) { Log.Error("Home focus memory guard", ex); }
        };
        Background = null;
        ContentFrame.Navigated += (_, _) =>
        {
            if (_sharedHeroLanding is { } old && !HasLandingPage(old))
                (Frame as PageFrame)?.ClearLandingHero(old);
            _sharedHeroLanding = ContentFrame.Content as BrowsePage;
            // A Rust bar that failed to open tries again on the next page.
            RetryRustBar();
        };
        ConfigureTopBar();

        Root.GotFocus += OnAnyFocus;
        InitializeProfileMenu();
        InitializeLibraryCascade();
        InitializeOfflinePill();
    }

    private bool FocusShellContent()
    {
        switch (ContentFrame.Content)
        {
            case BrowsePage browse: browse.FocusContent(); break;
            case CatalogGridPage grid: grid.FocusLibraryContent(); break;
            case RustGridPage rust: rust.RestoreFocus(); break;
            case RustLandingPage landing: landing.RestoreFocus(); break;
            case RustSearchPage search: search.FocusField(); break;
            case RequestsPage requests: requests.FocusContent(); break;
            case CalendarPage calendar: calendar.FocusContent(); break;
            default: return false;
        }
        return true;
    }

    private static bool IsWithin(DependencyObject? element, DependencyObject ancestor)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (ReferenceEquals(node, ancestor))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>Content pages reach the shell through this (sign-out on a dead session).</summary>
    internal static ShellPage? Current { get; private set; }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.NavigationMode != NavigationMode.Back)
            HomeFocusMemory = new();
#if DEBUG_SERVER
        _debugNavigationLoaded = false;
        XamlFocusRouter.TrackHome(HomeFocusMemory);
        if (DebugNoteNavigation(e.NavigationMode)) DebugUiMemory.State.Count(DebugUiCounter.ShellReturn);
#endif
        Log.Info("Shell: navigated to " + (e.Parameter as string ?? ""));
        Current = this;
        CacheTopBarAccent();
        RetryRustBar();
        _signingOut = false;
        // Recovery runs after the saved login and acting profile have both been restored.
        _ = PlaybackSessions.ReplayAsync();
        // A sign-in (the shell opening for a profile) reads the connection speed; a due test follows.
        ConnectionSpeedService.Start();
        ConnectionSpeedService.Check("sign-in");
        // Capability probing must not depend on a successful library-list load. TvMainShell.kt starts
        // the rating-source probe first, so the Sort panels' Rotten Tomatoes gate isn't held back.
        _ = RefreshRatingSourcesAsync();
        _ = RefreshRequestsCapabilityAsync();
#if DEBUG_SERVER
        // Re-entry experiment "shell-cache" (docs/ui-memory.md): Back built this shell anew; it opens where the dropped one was.
        if (DebugRestoreFreshShell(e.NavigationMode)) return;
#endif

        // Back from a detail page: the cached shell keeps its tabs and content; just restore focus.
        if (e.NavigationMode == NavigationMode.Back && _tabs.Count > 0)
        {
            // TvSettingsScreen.kt.onNavigateHome does not return to the library/avatar that opened it.
            if (_settingsReturnHome)
            {
                _settingsReturnHome = false;
                _personalReturnToProfile = false;
                // TvMainShell.kt re-reads Show Audiobooks on every shell route change, so a switch made in Settings shows here.
                ShowRootTabs(TopMenuSettings.ShowAudiobooks(Session.Client));
                if (_searchSelected || _selected != HomeTab) Select(HomeTab);
            }
            if (_librariesWithCollections is null) _ = ProbeLibraryCollectionsAsync();
            // PageFrame restores the selected content while the incoming shell is still transparent.
#if DEBUG_SERVER
            _debugNavigationLoaded = true;
#endif
            return;
        }

        _settingsReturnHome = false;
        ShowProfileHeader();

        _rootTabs.Clear();
        _rootTabs.Add(new TabView("Home", null));
        try
        {
            _rootTabs.AddRange((await Session.Client!.Browse.LoadLibraryTabsAsync()).Select(tab => new TabView(tab.Title, tab)));
        }
        catch (Exception ex)
        {
            // Home still works without the library tabs.
            Log.Error("Library tabs", ex);
        }

        // Fixed roots after the library tabs, as TvTopMenuBar orders them.
        _rootTabs.Add(new TabView("For You", null, "foryou"));
        _rootTabs.Add(new TabView("Calendar", null, "calendar"));
        _audiobooksShown = null;
        ShowRootTabs(TopMenuSettings.ShowAudiobooks(Session.Client));
        Select(HomeTab);
#if DEBUG_SERVER
        _debugNavigationLoaded = true;
#endif
        _librariesWithCollections = null;
        _ = ProbeLibraryCollectionsAsync();
    }

    /// <summary>
    /// visibleTvRoots (TvMediaDestinations.kt:16-24, TvMainShell.kt:327-341): the root tabs, less Audiobooks unless
    /// Settings › General › Show Audiobooks is on (LibraryTabs.Visible). The bar is rebuilt only when that changes.
    /// </summary>
    private void ShowRootTabs(bool showAudiobooks)
    {
        if (_audiobooksShown == showAudiobooks) return;
        _audiobooksShown = showAudiobooks;
        var visible = LibraryTabs.Visible(_rootTabs.Select(tab => tab.LibraryTab).OfType<LibraryTab>().ToList(), showAudiobooks);
        _tabs.Clear();
        _tabs.AddRange(_rootTabs.Where(tab => tab.LibraryTab is null || visible.Contains(tab.LibraryTab))
            .Append(_searchTab).OrderBy(tab => tab.Destination));
        // The Rust bar and the shell model take the new tabs; a cached shell coming back from Settings may lay the bar out
        // only after this, and RestoreFocus sends it again.
        UpdateTopBarFocus();
        _tabsRefiltered = true;
    }

    /// <summary>The avatar and the profile dropdown's header for the acting profile; the menu's profile row follows.</summary>
    private void ShowProfileHeader()
    {
        var name = Session.ProfileName ?? Session.Client?.Account?.Username ?? "?";
        _profileInitial = name.Substring(0, 1).ToUpperInvariant();
        _profileName = name;
        _profileServer = AppSettings.Servers.Active?.DisplayName ?? Session.Client?.Server.Host ?? string.Empty;
        _ = RefreshProfileRowAsync();
        // The bar's avatar and the menu's header: the picture when the profile has one, else the initial.
        LoadRustAvatar(Session.ProfileAvatar);
        UpdateTopBarFocus();
    }

    private async Task RefreshProfileRowAsync()
    {
        if (Session.Client is not { } client)
        {
            return;
        }

        var profileId = client.ProfileId;
        try
        {
            var profiles = await client.GetProfilesAsync();
            if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profileId)
            {
                return;
            }

            // AuthService.swift reconcileAvailableProfiles (Apple b5c73e3a): the list names no profile now, so a
            // deleted active profile reads as missing here rather than as a 404, and Who's watching comes back.
            if (profileId is not null && DeletedProfileRecovery.ActiveProfileMissing(profiles, profileId)
                && Session.ReturnToProfilePicker(client, profileId))
            {
                return;
            }

            ShowProfileRow(ProfileMenu.Row(profiles.Count, client.Profiles.MaxProfiles));
            Session.RecordProfileCount(client, profiles.Count);
        }
        catch (Exception ex)
        {
            // The menu keeps the profile row it has.
            Log.Error("Profile list", ex);
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _collectionProbe?.Cancel();
        _requestsProbe?.Cancel();
        SignOutPrompt.Hide();
        LeavePromptHost.Hide();
        if (Current == this)
        {
            Current = null;
        }
#if DEBUG_SERVER
        // Re-entry experiment "shell-cache" (docs/ui-memory.md): with it off, this shell drops out of the Frame's page cache.
        DebugLeave(e);
#endif
    }

    internal OverlayMenuPanel? GetCardMenuOverlay(Page page) =>
        ReferenceEquals(ContentFrame.Content, page) ? ContentCardMenu : null;

    internal bool HasLandingPage(Page page) => ReferenceEquals(ContentFrame.Content, page);


    internal SkylineModalDialog? GetLandingReader(Page page) =>
        HasLandingPage(page) ? LandingSynopsisReader : null;

    private BrowsePage? _sharedHeroLanding;
    internal Page? ContentPage => ContentFrame.Content as Page;
#if DEBUG_SERVER
    internal string DebugTab => _searchSelected ? "Search" : _selected?.Title ?? "none";
#endif

    /// <summary>The outer PageFrame owns return timing; the selected root screen owns the target.</summary>
    internal Task PrepareReturnArtworkAsync(CancellationToken cancellation) =>
        ContentFrame.Content is BrowsePage browse ? browse.PrepareReturnArtworkAsync(cancellation) : Task.CompletedTask;

    public void RestoreFocus()
    {
        // A bar rebuilt while the cached shell was out of the tree has its tab buttons only once laid out (ShowRootTabs).
        if (_tabsRefiltered)
        {
            _tabsRefiltered = false;
            UpdateChecked();
        }

        if (_personalReturnToProfile)
        {
            _personalReturnToProfile = false;
            DismissProfileMenu();
        }
        else
        {
            // TvRecommendationsScreen.kt / TvForYouEntryRequest.kt retain the saved-list selection
            // on detail return. Restore the existing root; only an explicit tab/dropdown pick resets it.
            (ContentFrame.Content as IRestoresFocus)?.RestoreFocus();
        }
    }

    public LeaveDialog LeavePrompt => LeavePromptHost;

    /// <summary>Back chain (guide §7): panel → close; content → top bar; another tab → Home; Home → leave the app.</summary>
    public bool OnBack()
    {
        if (SignOutPrompt.Dismiss()) return true;
        // The dialog takes Back on release itself; a second Back while it opens must not reach Home (BK-2).
        if (LeavePromptHost.IsOpen) return true;
        if (_profileMenuOpen)
        {
            DismissProfileMenu();
            return true;
        }
        // TvShellFocusState.kt: an open panel closes onto its anchor tab before content sees Back.
        if (_libraryMenuOpen || _forYouMenuOpen)
        {
            DismissCascade();
            return true;
        }

        if (ContentFrame.Content is IBackHandler content && content.OnBack()) return true;
        if (ContentFrame.Content is RequestsPage { UsesRustLanding: true })
        {
            Select(HomeTab);
            FocusHomeTab();
            return true;
        }
        if (ContentFrame.Content is RequestsPage)
        {
            // TvMainShell.kt delegates secondary-route Back to navigation, even from content.
            if (ContentFrame.CanGoBack) ContentFrame.GoBack();
            else if (_rootTabs.Count > 0) Select(HomeTab);
            return true;
        }
        // BK-1 on the Rust landing: another landing goes Home, Home's own Back asks to leave (App's dialog).
        // BK-4 on the Rust Search: Back from its field (or the bar) goes Home; below the field it took Back itself.
        if (ContentFrame.Content is RustSearchPage)
        {
            Select(HomeTab);
            FocusHomeTab();
            return true;
        }
        if (ContentFrame.Content is RustLandingPage { HasFocus: true })
        {
            if (!_searchSelected && _selected == HomeTab) return false;
            Select(HomeTab);
            FocusHomeTab();
            return true;
        }
        // TvMainShell.kt / TvShellFocusState.kt: Back climbs to the selected root tab with dwell suppressed, rather than
        // immediately reopening that tab's preview dropdown. While the Rust bar is down there is no bar to climb to: Back
        // goes on to Home, then to leaving.
        if (!ShellHasFocus && EnterShell(CurrentAnchor, quiet: true, "back")) return true;

        if (_searchSelected || _selected != HomeTab)
        {
            Select(HomeTab);
            FocusHomeTab();
            return true;
        }

        return false;
    }

    /// <summary>Pressing a tab commits it (guide §7): its page replaces the content in place.</summary>
    private void Select(TabView tab)
    {
        ClosePanels();
        _searchSelected = ReferenceEquals(tab, _searchTab);
        if (_searchSelected)
        {
            UpdateChecked();
            ShowContent(SearchPageType, string.Empty);
            return;
        }
        _selected = tab;
        UpdateChecked();
        if (tab.Page == "foryou")
        {
            ShowContent(LandingPages.Type, BrowsePage.ForYouParameter);
        }
        else if (tab.Page == "calendar")
        {
            ShowContent(typeof(CalendarPage), string.Empty);
        }
        else if (tab.LibraryTab is { } libraryTab)
        {
            var scope = ScopeFor(libraryTab);
            ShowContent(LandingPages.Type, new LibraryRecommendedEntry(scope.Id!, scope.Name ?? libraryTab.Title, LibraryMediaScope(libraryTab)));
        }
        else
        {
            ShowContent(LandingPages.Type, BrowsePage.HomeParameter);
        }
    }

    private void UpdateChecked() => UpdateTopBarFocus();

    private void ShowContent(Type page, object parameter)
    {
        ContentFrame.Navigate(page, parameter);
        ContentFrame.BackStack.Clear();
    }

    /// <summary>TvTopMenuBar.kt: Up from the first row enters the selected tab, never a sideways neighbour.</summary>
    /// <summary>The page the top bar's Search opens: RustSearchPage under the debug switch rust-search.</summary>
    internal static Type SearchPageType =>
        RustSearchSwitch.Enabled ? typeof(RustSearchPage) :
        typeof(SearchPage);

    /// <summary>Focus to the selected tab through the shell model; false while the Rust bar is down (nothing to focus).</summary>
    internal bool FocusSelectedTab() => EnterShell(CurrentAnchor, quiet: false, "selected tab");

    /// <summary>Back's way to Home's tab through the shell model; while the Rust bar is down, Home's content once loaded.</summary>
    private void FocusHomeTab()
    {
        if (EnterShell(AnchorIndex(HomeTab), quiet: false, "home tab")) return;
        _ = Dispatcher.RunAsync(Windows.UI.Core.CoreDispatcherPriority.Low, () => FocusShellContent());
    }

    /// <summary>The library a tab shows: the persisted choice, else the first by server sort order (guide §3.1).</summary>
    private static UserLibrary ScopeFor(LibraryTab tab)
    {
        var saved = AppSettings.GetLibraryScope(Session.Client?.ProfileId, tab.Type.ToString());
        return tab.Libraries.FirstOrDefault(library => library.Id == saved) ?? tab.Libraries[0];
    }

    private void OpenLibraryPanel(TabView tab)
    {
        if (ReferenceEquals(_panelTab, tab)) return;
        if (tab.Page == "foryou") OpenForYouCascade(tab);
        else OpenLibraryCascade(tab);
    }

    /// <summary>A library row of the Library menu: that library becomes the tab's scope, and the tab opens on it.</summary>
    private void ChooseLibrary(LibraryChoiceView choice)
    {
        if (_panelTab is { LibraryTab: { } libraryTab } tab)
        {
            AppSettings.SetLibraryScope(Session.Client?.ProfileId, libraryTab.Type.ToString(), choice.Id);
            Select(tab);
        }
    }

    private void ClosePanels()
    {
        CloseLibraryCascade();
        _panelTab = null;
        _libraryMenuOpen = false;
        _forYouMenuOpen = false;
        _profileMenuOpen = false;
        UpdateTopBarFocus();
        ShellPanelsClosed();
    }

    /// <summary>Close panels when focus leaves the bar and refresh the bar visuals.</summary>
    private void OnAnyFocus(object sender, RoutedEventArgs e)
    {
        if (!ReferenceEquals(e.OriginalSource, _shellHost)) ClosePanels();
        else UpdateTopBarFocus();
    }

    /// <summary>Whether XAML focus is on the bar's focus host (the shell model has the bar).</summary>
    private bool ShellHasFocus => _shellHost is not null && ReferenceEquals(FocusManager.GetFocusedElement(), _shellHost);

    private void SwitchProfile(bool add = false)
    {
        if (ContentFrame.Content is BrowsePage browse) browse.PauseHomeForNavigation();
        Session.SwitchProfile(Frame, add);
    }

    /// <summary>TvMainShell.kt / TvSettingsScreen.kt: hide all shell chrome and return to Home.</summary>
    internal void OpenSettings()
    {
        if (Current != this || !ReferenceEquals(Frame.Content, this)) return;
        ClosePanels();
        _personalReturnToProfile = false;
        _settingsReturnHome = true;
        if (ContentFrame.Content is BrowsePage browse) browse.PauseHomeForNavigation();
        Frame.Navigate(typeof(SettingsPage));
    }

    /// <summary>Pushes a title's detail page full screen over the shell (Skyline: detail has no top bar).</summary>
    internal void OpenDetail(string contentId, string? type = null)
    {
        ClosePanels();
        DetailRoute.Navigate(Frame, contentId, type, type is null ? contentId : new DetailLoadingEntry(contentId, type));
    }

    internal void OpenLandingDetail(string contentId, string? type = null)
    {
        ClosePanels();
        DetailRoute.Navigate(Frame, contentId, type, new LandingDetailEntry(contentId, type));
    }


    /// <summary>TvCalendarScreen carries an exact episode selection into the combined Series page.</summary>
    internal void OpenDetail(SeriesDetailEntry entry)
    {
        ClosePanels();
        var (page, parameter) = DetailRoute.Target(entry);
        Frame.Navigate(page, parameter);
    }

    /// <summary>Pushes a player over the shell as OpenDetail pushes Detail, so Back from it returns to the cached shell.</summary>
    internal void OpenPlayer(PlayerRequest request)
    {
        ClosePanels();
        Frame.Navigate(typeof(PlayerPage), request);
    }

    /// <summary>TvAppNavigation.kt keeps the server for Login unless the viewer explicitly removes it.</summary>
    internal async Task SignOutAsync(bool removeServer = false)
    {
        if (_signingOut) return;
        _signingOut = true;
        await Session.SignOutAsync(removeServer);
        if (Current == this && Session.Client is null)
        {
            // Removal resolves the MRU survivor; keeping the entry returns to Login on the same server.
            if (MainPage.TryOpenSaved(Frame)) return;
            Frame.Navigate(typeof(MainPage));
            Frame.BackStack.Clear();
        }
    }
}
