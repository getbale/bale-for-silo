#if DEBUG_SERVER
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Re-entry experiment "shell-cache" (docs/ui-memory.md, "Fresh shell and Home tree"): is XAML putting the cached shell's
/// large tree back what keeps the ~160 MiB a first Home return adds? With the switch off, a shell leaving the root Frame
/// drops out of the Frame's page cache, so Back builds a new ShellPage and Home page instead. Setting
/// Page.NavigationCacheMode to Disabled while the page still has its Frame removes the cache entry at once
/// (microsoft-ui-xaml Page_Partial.cpp → Frame::RemovePageFromCache → NavigationCache::UncachePageContent); the new
/// instance gets Required from its XAML and is cached as usual until it is left in turn. The dropped shell leaves its tabs,
/// selection and Home rows/view in <see cref="DebugShellHandoffs"/>, so the new one opens where the user was without
/// reading Home or the library tabs again, and it releases its own tree once its fade has unloaded it.
/// </summary>
public sealed partial class ShellPage
{
    private bool _debugDropped;

    /// <summary>OnNavigatedFrom: drop this shell from the Frame's cache and leave its state for the next one.</summary>
    private void DebugLeave(NavigationEventArgs e)
    {
        // The debug home command navigates the shell to itself; that is not a departure.
        if (_debugDropped || ReferenceEquals(e.Content, this) || DebugReentry.Switches.Enabled("shell-cache")) return;
        _debugDropped = true;
        DebugShellHandoff? handoff = null;
        try
        {
            // Sign-out and the profile picker replace the shell for good: nothing would take a hand-over. A shell left before
            // its bar was built (the library tabs still loading) has nothing complete to hand over either.
            var replaced = e.SourcePageType == typeof(MainPage) || e.SourcePageType == typeof(ProfilesPage);
            if (!replaced && _tabs.Count > 0 && Session.Client is { } client)
            {
                handoff = new DebugShellHandoff(
                    client,
                    client.ProfileId,
                    _rootTabs.Select(tab => new DebugShellTab(tab.Title, tab.LibraryTab, tab.Page)).ToList(),
                    _selected is null ? -1 : _rootTabs.IndexOf(_selected),
                    _searchSelected,
                    _settingsReturnHome,
                    _personalReturnToProfile,
                    _librariesWithCollections?.ToList(),
                    ContentFrame.Content is BrowsePage browse ? browse.DebugHomeHandoff() : null,
                    HomeFocusMemory);
            }
        }
        catch (Exception ex)
        {
            // Without a hand-over the next shell starts as a first entry does.
            Log.Error("Shell hand-over", ex);
        }
        DebugShellHandoffs.Leave(handoff);
        NavigationCacheMode = NavigationCacheMode.Disabled;
        Unloaded += DebugRetireDropped;
        DebugUiMemory.State.Count(DebugUiCounter.ShellUncached);
        Log.Info($"Shell: dropped from the page cache (shell-cache=off) handoff={(DebugShellHandoffs.Pending ? "kept" : "none")}");
    }

    /// <summary>
    /// OnNavigatedTo, before the cached-return branch: a new shell built on Back takes the dropped one's tabs, its selected
    /// root (Home after Settings) and, for Home, its rows and view. False leaves the cached return (a shell that was never
    /// dropped) or the ordinary first-entry path to run.
    /// </summary>
    private bool DebugRestoreFreshShell(NavigationMode mode)
    {
        if (mode != NavigationMode.Back)
        {
            // Sign-in, a profile pick or the debug home command start over: a hand-over never outlives them.
            DebugShellHandoffs.Drop();
            return false;
        }
        if (_debugDropped)
        {
            // The Frame handed back the shell it should have let go, already retired (or about to be): rebuild it like a
            // fresh one, from the hand-over or else from scratch. Nothing measured this way is a fresh-shell result.
            Log.Info("Shell: the Frame kept the dropped shell (its cache entry was not removed); rebuilding it");
            _debugDropped = false;
            Unloaded -= DebugRetireDropped;
            NavigationCacheMode = NavigationCacheMode.Required;
            _tabs.Clear();
        }
        else if (_tabs.Count > 0)
        {
            return false;
        }
        if (DebugShellHandoffs.TakeShell(Session.Client, Session.Client?.ProfileId) is not { RootTabs.Count: > 0 } handoff) return false;
        try
        {
            DebugRestore(handoff);
            return true;
        }
        catch (Exception ex)
        {
            // The ordinary first entry rebuilds the tabs and opens Home.
            Log.Error("Fresh shell restore", ex);
            return false;
        }
    }

    private void DebugRestore(DebugShellHandoff handoff)
    {
        if (handoff.FocusMemory is { } memory)
        {
            HomeFocusMemory = memory;
            XamlFocusRouter.TrackHome(memory);
        }
        _settingsReturnHome = false;
        _personalReturnToProfile = handoff.PersonalReturnToProfile;
        ShowProfileHeader();
        _rootTabs.Clear();
        _rootTabs.AddRange(handoff.RootTabs.Select(tab => new TabView(tab.Title, tab.LibraryTab, tab.Page)));
        _audiobooksShown = null;
        ShowRootTabs(TopMenuSettings.ShowAudiobooks(Session.Client));
        var index = handoff.SelectedRoot(candidate => _tabs.Contains(_rootTabs[candidate]));
        var root = _rootTabs[index];
        var home = false;
        if (handoff.OpensSearch)
        {
            // As when selecting Search: Search replaces the content and the selected tab stays underneath. Its query is not kept.
            _selected = root;
            _searchSelected = true;
            UpdateChecked();
            ShowContent(SearchPageType, string.Empty);
        }
        else
        {
            // Only Home takes the rows (BrowsePage.DebugSeedHome, during this navigation); other roots read their own.
            home = root.LibraryTab is null && root.Page is null && handoff.Home is not null;
            DebugShellHandoffs.OfferHome(home ? handoff.Home : null);
            try { Select(root); }
            finally { DebugShellHandoffs.OfferHome(null); }
        }

        _librariesWithCollections = handoff.LibrariesWithCollections is { } ids ? new HashSet<string>(ids) : null;
        if (_librariesWithCollections is null) _ = ProbeLibraryCollectionsAsync();
        _debugNavigationLoaded = true;
        DebugUiMemory.State.Count(DebugUiCounter.ShellRestored);
        Log.Info($"Shell: fresh shell restored tab={index}{(handoff.OpensSearch ? " search" : string.Empty)} home-rows={(home ? "kept" : "none")}");
    }

    /// <summary>The dropped shell's fade has unloaded it: release its tree now rather than at some later collection.</summary>
    private void DebugRetireDropped(object sender, RoutedEventArgs e)
    {
        Unloaded -= DebugRetireDropped;
        _ = DebugRetireAfterFadeAsync();
    }

    private async Task DebugRetireAfterFadeAsync()
    {
        await PageFrame.WhenPageTransitionsSettleAsync(Frame as PageFrame);
        // A late Unloaded of a shell the Frame handed back (DebugRestoreFreshShell) must not retire the one on screen.
        if (!_debugDropped || IsLoaded) return;
        try
        {
            _dwell.Stop();
            _avatarDwell.Stop();
            _cascadeFollow.Stop();
            var rails = ContentFrame.Content is BrowsePage browse ? browse.DebugRetireRails() : 0;
            var released = UiResidency.RetirePage(this);
            Tabs.ItemsSource = null;
            DebugUiMemory.State.Count(DebugUiCounter.ShellRetired);
            Log.Info($"Shell: dropped shell retired rail-images={rails} {released}");
        }
        catch (Exception ex)
        {
            Log.Error("Dropped shell retirement", ex);
        }
    }
}
#endif
