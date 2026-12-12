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
/// Search, Home, library types and the trailing destinations share a centered icon group (B.7).
/// Tabs are ToggleButtons whose Checked state is the current destination.
/// </summary>
public sealed partial class ShellPage : Page, IBackHandler, IRestoresFocus, ILeaveHost
{
    // TvTopMenuBar.kt: the first preview waits 120ms; an open library/For You panel switches at once (OnTabFocus).
    private readonly DispatcherTimer _dwell = new() { Interval = TopMenuPreviewTiming.Delay(hasOpenPanel: false) };
    private readonly List<TabView> _tabs = new();
    private readonly TabView _searchTab = new("Search", null, "search");
    private TabView HomeTab => _rootTabs[0];
    private TabView? CurrentTab => _searchSelected ? _searchTab : _selected;
    private ToggleButton? CurrentTabButton => ButtonFor(CurrentTab);
    // Home, every library type tab the profile can see, For You and Calendar. The bar shows them less an opt-in tab that is
    // off (ShowRootTabs); the instances stay across a re-filter, so the selection survives it.
    private readonly List<TabView> _rootTabs = new();
    private bool? _audiobooksShown;
    private bool _tabsRefiltered;
    private TabView? _selected;
    private bool _searchSelected;
    private bool _settingsReturnHome;
    private Control? _dwellTab;
    private Control? _panelTab;
    private readonly TopMenuPanelMotion _libraryMenu;
    private readonly TopMenuPanelMotion _forYouMenu;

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
        };
        ConfigureTopBar();

        _libraryMenu = new TopMenuPanelMotion(LibraryMenu, LibraryPanel, LibrarySectionPanel);
        _forYouMenu = new TopMenuPanelMotion(ForYouPanel, ForYouPanel);
        _dwell.Tick += (_, _) =>
        {
            _dwell.Stop();
            if (_dwellTab is { FocusState: not FocusState.Unfocused } tab)
            {
                OpenLibraryPanel(tab);
            }
        };
        Root.GotFocus += OnAnyFocus;
        Root.GettingFocus += OnRootGettingFocus;
        TopBar.GettingFocus += OnTopBarGettingFocus;
        TopBar.PreviewKeyDown += OnTopBarPreviewKeyDown;
        InitializeProfileMenu();
        InitializeLibraryCascade();
        InitializeForYouCascade();
        InitializeOfflinePill();
    }

    /// <summary>
    /// Up from content lands on the selected tab (or Search on the search screen), never the control
    /// nearest on screen (TvTopMenuBar's enter target).
    /// </summary>
    private void OnTopBarGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
#if DEBUG_SERVER
        // The Rust bar's host takes focus itself and enters the model on the selected tab (OnShellHostFocus).
        if (RustShellKeys) return;
#endif
        try
        {
            if (ContentFrame.Content is CatalogGridPage { IsAlphabetOpen: true })
            {
                args.Cancel = true;
                return;
            }
            if (!_restoringProfileFocus && !ReferenceEquals(args.NewFocusedElement, _cascadeDismissTarget)
                && !IsInTopBar(args.OldFocusedElement) && IsInTopBar(args.NewFocusedElement)
                && (ContentFrame.Content is RequestsPage ? (Control)AvatarButton : CurrentTabButton) is { } target
                && !ReferenceEquals(target, args.NewFocusedElement))
            {
                args.TrySetNewFocusedElement(target);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Top bar focus", ex);
        }
    }

    /// <summary>Move through the ordered group and profile, stopping at either end (TB-8).</summary>
    private void OnTopBarPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
#if DEBUG_SERVER
        if (RustShellOwnsKeys(e.OriginalSource)) return;
#endif
        var left = e.Key is Windows.System.VirtualKey.Left or Windows.System.VirtualKey.GamepadDPadLeft or Windows.System.VirtualKey.GamepadLeftThumbstickLeft;
        var right = e.Key is Windows.System.VirtualKey.Right or Windows.System.VirtualKey.GamepadDPadRight or Windows.System.VirtualKey.GamepadLeftThumbstickRight;
        var up = e.Key is Windows.System.VirtualKey.Up or Windows.System.VirtualKey.GamepadDPadUp or Windows.System.VirtualKey.GamepadLeftThumbstickUp;
        var down = e.Key is Windows.System.VirtualKey.Down or Windows.System.VirtualKey.GamepadDPadDown or Windows.System.VirtualKey.GamepadLeftThumbstickDown;
        if (down)
        {
            // TvTopMenuBar.kt: Down enters the avatar/library panel, otherwise remembered content.
            if (!OpenTopBarMenu(e.OriginalSource as Control) && !FocusShellContent()) return;

            e.Handled = true;
            return;
        }

        if (left || right)
        {
            // Pages without a landing focus map still traverse the same ordered group.
            var controls = _tabs.Select(ButtonFor).OfType<Control>().Append(AvatarButton).ToList();
            int index = controls.FindIndex(control => ReferenceEquals(control, e.OriginalSource));
            if (index >= 0)
            {
                int next = index + (left ? -1 : 1);
                if (next >= 0 && next < controls.Count) controls[next].Focus(FocusState.Keyboard);
                e.Handled = true;
                return;
            }
        }
        if (up) e.Handled = true;
    }

    private bool OpenTopBarMenu(Control? anchor)
    {
        if (ReferenceEquals(anchor, AvatarButton))
        {
            OpenProfilePanel();
            return true;
        }
        if (anchor is not { DataContext: TabView { LibraryTab.Libraries.Count: > 0 } or TabView { Page: "foryou" } })
            return false;

        _dwell.Stop();
        OpenLibraryPanel(anchor);
        if (_forYouMenu.IsOpen) FocusForYouCascadeEntry();
        else FocusLibraryCascadeEntry();
        return true;
    }

    private bool FocusShellContent()
    {
        switch (ContentFrame.Content)
        {
            case BrowsePage browse: browse.FocusContent(); break;
            case CatalogGridPage grid: grid.FocusLibraryContent(); break;
#if DEBUG_SERVER
            case RustGridPage rust: rust.RestoreFocus(); break;
#if DEBUG_SERVER
            case RustLandingPage landing: landing.RestoreFocus(); break;
            case RustSearchPage search: search.FocusField(); break;
#endif
#endif
            case RequestsPage requests: requests.FocusContent(); break;
            case CalendarPage calendar: calendar.FocusContent(); break;
            default: return false;
        }
        return true;
    }

    /// <summary>TvMainShell.kt cancels every focus exit from the open profile dropdown, without a scrim.</summary>
    private void OnRootGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (ProfilePanel.Visibility == Visibility.Visible && IsWithin(args.OldFocusedElement, ProfilePanel)
                && !IsWithin(args.NewFocusedElement, ProfilePanel))
            {
                args.Cancel = true;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Profile panel focus", ex);
        }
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
        // The avatar is the only control until the tabs load; given the page's first focus, it would open its menu.
        AvatarButton.IsTabStop = false;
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
        AvatarButton.IsTabStop = true;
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
        Tabs.ItemsSource = _tabs.ToList();
        Tabs.UpdateLayout();
        // A cached shell coming back from Settings may lay the new bar out only after this; RestoreFocus checks it again.
        _tabsRefiltered = true;
    }

    /// <summary>The avatar and the profile dropdown's header for the acting profile; the menu's profile row follows.</summary>
    private void ShowProfileHeader()
    {
        var name = Session.ProfileName ?? Session.Client?.Account?.Username ?? "?";
        AvatarInitial.Text = PanelInitial.Text = name.Substring(0, 1).ToUpperInvariant();
        PanelProfileName.Text = name;
        PanelServer.Text = AppSettings.Servers.Active?.DisplayName ?? Session.Client?.Server.Host ?? string.Empty;
        _ = RefreshProfileRowAsync();
        if (Session.ProfileAvatar is { } avatar)
        {
            AvatarPicture.Fill = new ImageBrush { ImageSource = ProfileView.AvatarImage(avatar, 28), Stretch = Stretch.UniformToFill };
            PanelPicture.Fill = new ImageBrush { ImageSource = ProfileView.AvatarImage(avatar, 28), Stretch = Stretch.UniformToFill };
            AvatarPicture.Visibility = PanelPicture.Visibility = Visibility.Visible;
        }
#if DEBUG_SERVER
        LoadRustAvatar(Session.ProfileAvatar);
#endif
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
        _dwell.Stop();
        _avatarDwell.Stop();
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
#if DEBUG_SERVER
    internal Page? DebugContentPage => ContentFrame.Content as Page;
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
        if (ProfilePanel.Visibility == Visibility.Visible)
        {
            DismissProfileMenu();
            return true;
        }
        // TvShellFocusState.kt: an open panel closes onto its anchor tab before content sees Back.
        if (_libraryMenu.IsOpen || _forYouMenu.IsOpen)
        {
            DismissCascade();
            return true;
        }

        if (ContentFrame.Content is IBackHandler content && content.OnBack()) return true;
        if (ContentFrame.Content is RequestsPage)
        {
            // TvMainShell.kt delegates secondary-route Back to navigation, even from content.
            if (ContentFrame.CanGoBack) ContentFrame.GoBack();
            else if (_rootTabs.Count > 0) Select(HomeTab);
            return true;
        }
#if DEBUG_SERVER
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
#endif
        if (!IsInTopBar(FocusManager.GetFocusedElement() as DependencyObject))
        {
            // TvMainShell.kt / TvShellFocusState.kt: Back climbs to the selected root tab with
            // dwell suppressed, rather than immediately reopening that tab's preview dropdown.
            FocusAfterCascadeDismiss(CurrentTabButton);
            return true;
        }

        if (_searchSelected || _selected != HomeTab)
        {
            Select(HomeTab);
            FocusHomeTab();
            return true;
        }

        return false;
    }

    private void OnTabClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: TabView tab })
        {
            Select(tab);
        }
    }

    private void OnTabFocus(object sender, RoutedEventArgs e)
    {
        _dwell.Stop();
        if (ReferenceEquals(sender, _cascadeDismissTarget))
        {
            _cascadeDismissTarget = null;
            return;
        }
        // A tab leaving the tree (Home from Detail with the browse tree detached) can still raise GotFocus, and its
        // DataContext getter then fails with E_FAIL (console 0.2.9032.18 crash): treat it as no tab.
        object? context;
        try
        {
            context = (sender as FrameworkElement)?.DataContext;
        }
        catch (System.Runtime.InteropServices.COMException)
        {
            ClosePanels();
            return;
        }
        // Match on Control: under Native AOT a sender can arrive typed as its base class.
        if (sender is Control button && context is TabView { LibraryTab.Libraries.Count: > 0 } or TabView { Page: "foryou" })
        {
            // TvTopMenuBar.kt samples openPanel on focus; retain the old preview until this delay ends.
            var delay = TopMenuPreviewTiming.Delay(
                hasOpenPanel: _libraryMenu.IsOpen || _forYouMenu.IsOpen);
            if (RoutesLandingFocus)
                delay = Bale.Core.Browse.FocusRouter.TopBarMenuDwell;
            _dwellTab = button;
            if (delay <= TimeSpan.Zero)
            {
                // TopMenuPanelSwitchDelayMillis = 0: a showing menu swaps to this tab's at once, as the dwell tick would.
                OpenLibraryPanel(button);
                return;
            }
            _dwell.Interval = delay;
            _dwell.Start();
        }
        else
        {
            ClosePanels();
        }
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

    private ToggleButton? ButtonFor(TabView? tab) =>
        tab is not null && Tabs.ContainerFromItem(tab) is DependencyObject container ? FindChild<ToggleButton>(container) : null;

    private void ShowContent(Type page, object parameter)
    {
        ContentFrame.Navigate(page, parameter);
        ContentFrame.BackStack.Clear();
    }

    /// <summary>TvTopMenuBar.kt: Up from the first row enters the selected tab, never a sideways neighbour.</summary>
    /// <summary>The page the top bar's Search opens: RustSearchPage under the debug switch rust-search.</summary>
    internal static Type SearchPageType =>
#if DEBUG_SERVER
        DebugRustSearch.Enabled ? typeof(RustSearchPage) :
#endif
        typeof(SearchPage);

    internal bool FocusSelectedTab()
    {
#if DEBUG_SERVER
        if (EnterShell(CurrentAnchor, quiet: false, "selected tab")) return true;
#endif
        return CurrentTabButton?.Focus(FocusState.Programmatic) == true;
    }

    /// <summary>Back's way to Home's tab: the button, or the Rust bar's model under rust-shell.</summary>
    private void FocusHomeTab()
    {
#if DEBUG_SERVER
        if (EnterShell(AnchorIndex(HomeTab), quiet: false, "home tab")) return;
#endif
        ButtonFor(HomeTab)?.Focus(FocusState.Programmatic);
    }

    /// <summary>The library a tab shows: the persisted choice, else the first by server sort order (guide §3.1).</summary>
    private static UserLibrary ScopeFor(LibraryTab tab)
    {
        var saved = AppSettings.GetLibraryScope(Session.Client?.ProfileId, tab.Type.ToString());
        return tab.Libraries.FirstOrDefault(library => library.Id == saved) ?? tab.Libraries[0];
    }

    private void OpenLibraryPanel(Control tabButton)
    {
        if (ReferenceEquals(_panelTab, tabButton)) return;
        if (tabButton.DataContext is TabView { Page: "foryou" }) OpenForYouCascade(tabButton);
        else OpenLibraryCascade(tabButton);
    }

    private void OnLibraryRowClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: LibraryChoiceView choice }
            && _panelTab?.DataContext is TabView { LibraryTab: { } libraryTab } tab)
        {
            AppSettings.SetLibraryScope(Session.Client?.ProfileId, libraryTab.Type.ToString(), choice.Id);
            Select(tab);
        }
    }

    private void ClosePanels()
    {
        CloseLibraryCascade();
        _dwell.Stop();
        _dwellTab = null;
        if (_panelTab is not null)
        {
            _panelTab.XYFocusDown = null;
            _panelTab = null;
        }

        _avatarDwell.Stop();
        _profileMenuEntered = false;
        AvatarButton.XYFocusDown = null;
        _libraryMenu.Close();
        _forYouMenu.Close();
        ProfilePanel.Visibility = Visibility.Collapsed;
        UpdateTopBarFocus();
#if DEBUG_SERVER
        ShellPanelsClosed();
#endif
    }

    /// <summary>Close panels when focus leaves the bar and refresh the bar visuals.</summary>
    private void OnAnyFocus(object sender, RoutedEventArgs e)
    {
        var inBar = IsInTopBar(e.OriginalSource as DependencyObject);
        if (!inBar || e.OriginalSource is FrameworkElement { DataContext: TabView { Page: "search" } })
        {
            ClosePanels();
        }
        else UpdateTopBarFocus();
    }

    private bool IsInTopBar(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node == TopBar || node == LibraryPanel || node == LibrarySectionPanel || node == ForYouPanel || node == ProfilePanel)
            {
                return true;
            }
        }

        return false;
    }

    private void OnSwitchProfileClick(object sender, RoutedEventArgs e)
    {
        ClosePanels();
        SwitchProfile();
    }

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
#if DEBUG_SERVER
        if (RustDetailFor(type)) { Frame.Navigate(typeof(RustDetailPage), new RustDetailEntry(contentId)); return; }
#endif
        Frame.Navigate(typeof(DetailPage), type is null ? contentId : new DetailLoadingEntry(contentId, type));
    }

    internal void OpenLandingDetail(string contentId, string? type = null)
    {
        ClosePanels();
#if DEBUG_SERVER
        if (RustDetailFor(type)) { Frame.Navigate(typeof(RustDetailPage), new RustDetailEntry(contentId)); return; }
#endif
        Frame.Navigate(typeof(DetailPage), new LandingDetailEntry(contentId, type));
    }

#if DEBUG_SERVER
    /// <summary>The debug switch rust-detail: a movie's or a series' Detail drawn by native/bale-ui; the rest stays on DetailPage.</summary>
    private static bool RustDetailFor(string? type) => type is "movie" or "series" && DebugRustDetail.Enabled;
#endif

    /// <summary>TvCalendarScreen carries an exact episode selection into the combined Series page.</summary>
    internal void OpenDetail(SeriesDetailEntry entry)
    {
        ClosePanels();
        Frame.Navigate(typeof(DetailPage), entry);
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

    private static T? FindChild<T>(DependencyObject parent) where T : DependencyObject
    {
        if (parent is T self)
        {
            return self;
        }

        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            if (FindChild<T>(VisualTreeHelper.GetChild(parent, i)) is { } match)
            {
                return match;
            }
        }

        return null;
    }
}
