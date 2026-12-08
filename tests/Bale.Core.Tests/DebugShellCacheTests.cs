using Bale.Core.Browse;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The re-entry experiments "shell-cache" and "home-tree" (docs/ui-memory.md, "Fresh shell and Home tree"): the hand-over
/// rules and the Home state a seeded page starts from run here; the pages compile only on Windows, so their wiring is
/// pinned by source, as the other Xbox wiring tests do. The fresh-shell experiment remains debug-only;
/// ordinary Home returns and playback share production row rebuild helpers.
/// </summary>
public sealed class DebugShellCacheTests
{
    private const StringComparison Ordinal = StringComparison.Ordinal;

    private static MediaRow Row(string id, params string[] items) => new(id, id, "recently_added", false, CardShape.Poster,
        items.Select(item => new MediaCard(item, "movie", item, null, null, null, null, null, null, null, null, null, null, [], null, null, null)).ToList());

    private static DebugShellHandoff Handoff(object client, string? profile, int selected = 0, bool search = false, bool settings = false) =>
        new(client, profile,
            [new("Home", null, null), new("Movies", new LibraryTab(LibraryTabType.Movies, []), null), new("For You", null, "foryou")],
            selected, search, settings, PersonalReturnToProfile: false, LibrariesWithCollections: null, Home: null);

    private static BrowseTreeView View() => new(new BrowseReturnTarget("recent", "m1", 0, 0),
        new Dictionary<string, string> { ["recent"] = "m1" }, new Dictionary<string, double> { ["recent"] = 120 }, 40, "m1");

    [Fact]
    public void ShellCacheDefaultsOnButHomeTreeDefaultsOff()
    {
        var names = DebugReentrySwitches.Names.Split('|');
        Assert.Contains("shell-cache", names);
        Assert.Contains("home-tree", names);
        var switches = new DebugReentrySwitches();
        Assert.True(switches.Enabled("shell-cache"));
        Assert.False(switches.Enabled("home-tree"));
        Assert.EndsWith("shell-cache=on home-tree=off playback-teardown=on", switches.Describe());
        Assert.True(switches.TryApply(new Dictionary<string, string> { ["shell-cache"] = "off" }));
        Assert.EndsWith("shell-cache=off home-tree=off playback-teardown=on", switches.Describe());
    }

    [Fact]
    public void AHandOverIsTakenOnceAndOnlyForTheSameSessionAndProfile()
    {
        var client = new object();
        try
        {
            DebugShellHandoffs.Leave(Handoff(client, "p1"));
            Assert.True(DebugShellHandoffs.Pending);
            // Another profile, another session or none: nothing is taken, and the hand-over is used up all the same.
            Assert.Null(DebugShellHandoffs.TakeShell(client, "p2"));
            Assert.False(DebugShellHandoffs.Pending);
            Assert.Null(DebugShellHandoffs.TakeShell(client, "p1"));
            DebugShellHandoffs.Leave(Handoff(client, "p1"));
            Assert.Null(DebugShellHandoffs.TakeShell(new object(), "p1"));
            DebugShellHandoffs.Leave(Handoff(client, "p1"));
            Assert.Null(DebugShellHandoffs.TakeShell(null, "p1"));

            var handoff = Handoff(client, "p1");
            DebugShellHandoffs.Leave(handoff);
            Assert.Same(handoff, DebugShellHandoffs.TakeShell(client, "p1"));
            Assert.Null(DebugShellHandoffs.TakeShell(client, "p1"));

            // Home's part is offered for the fresh shell's own Home navigation, and taken once by the same session.
            var home = new DebugHomeHandoff(client, "p1", [Row("recent", "m1")], View());
            DebugShellHandoffs.OfferHome(home);
            Assert.Null(DebugShellHandoffs.TakeHome(client, "p2"));
            Assert.Null(DebugShellHandoffs.TakeHome(client, "p1"));
            DebugShellHandoffs.OfferHome(home);
            Assert.Same(home, DebugShellHandoffs.TakeHome(client, "p1"));
            Assert.Null(DebugShellHandoffs.TakeHome(client, "p1"));

            // A newer departure replaces everything; Drop (any shell navigation but Back) clears it.
            DebugShellHandoffs.OfferHome(home);
            DebugShellHandoffs.Leave(handoff);
            Assert.Null(DebugShellHandoffs.TakeHome(client, "p1"));
            DebugShellHandoffs.Leave(null);
            Assert.False(DebugShellHandoffs.Pending);
            DebugShellHandoffs.Leave(handoff);
            DebugShellHandoffs.OfferHome(home);
            DebugShellHandoffs.Drop();
            Assert.False(DebugShellHandoffs.Pending);
            Assert.Null(DebugShellHandoffs.TakeHome(client, "p1"));
        }
        finally
        {
            DebugShellHandoffs.Drop();
        }
    }

    [Fact]
    public void TheFreshShellOpensTheSelectedRootUnlessSettingsSentItHome()
    {
        var client = new object();
        Assert.Equal(1, Handoff(client, null, selected: 1).SelectedRoot(_ => true));
        Assert.Equal(2, Handoff(client, null, selected: 2).SelectedRoot(_ => true));
        // TvSettingsScreen.kt onNavigateHome, as on the cached shell; a tab the bar no longer shows; no or a stale tab.
        Assert.Equal(0, Handoff(client, null, selected: 1, settings: true).SelectedRoot(_ => true));
        Assert.Equal(0, Handoff(client, null, selected: 1).SelectedRoot(index => index != 1));
        Assert.Equal(0, Handoff(client, null, selected: -1).SelectedRoot(_ => true));
        Assert.Equal(0, Handoff(client, null, selected: 3).SelectedRoot(_ => true));
        Assert.True(Handoff(client, null, selected: 1, search: true).OpensSearch);
        Assert.False(Handoff(client, null, selected: 1, search: true, settings: true).OpensSearch);
    }

    [Fact]
    public void ASeededHomeHoldsItsReturnReadBehindFocusAsTheCachedHomeDoes()
    {
        IReadOnlyList<MediaRow> rows = [Row("continue", "m1", "m2"), Row("recent", "m3")];
        // The cached page: its first read, shown, then hidden by the navigation to Detail.
        var cached = new HomeFeedState();
        Assert.True(cached.Apply(cached.BeginLoad()!, rows));
        Assert.Null(cached.OnShown());
        cached.OnHidden();
        // BrowsePage.DebugSeedHome: the same rows without a read, then shown and hidden as the dropped page was.
        var seeded = new HomeFeedState();
        seeded.SetRows(rows);
        Assert.Null(seeded.OnShown());
        seeded.OnHidden();
        foreach (var state in new[] { cached, seeded })
        {
            Assert.False(state.IsLoading);
            Assert.Equal(2, state.Rows.Count);
            // Loaded with return focus pending: no read yet, and the events socket's signal waits too.
            Assert.Null(state.OnShown(deferUntilFocusRestored: true));
            Assert.Null(state.RequestRefresh());
            var read = state.OnFocusRestored();
            Assert.NotNull(read);
            Assert.True(read.Quiet);
            Assert.Null(state.RequestRefresh());
        }
    }

    [Fact]
    public void ReleaseBuildsHaveNoneOfTheFreshShellExperiment()
    {
        string[] hooks = ["DebugRestoreFreshShell", "DebugLeave", "DebugSeedHome", "_debugSkipCardFocus",
            "RecordShellReturn", "_debugNavigatingAt", "DebugShellHandoffs", "NavigationCacheMode"];
        foreach (var file in new[] { "ShellPage.xaml.cs", "BrowsePage.xaml.cs", "BrowsePage.Home.cs", Path.Combine("Services", "PageFrame.xaml.cs") })
        {
            var source = Source(file);
            var release = ReleaseView(source);
            Assert.All(hooks, hook => Assert.DoesNotContain(hook, release));
            // The hooks are there for debug-server builds (the same files, DEBUG_SERVER defined).
            Assert.Contains(hooks, hook => source.Contains(hook, Ordinal));
        }
        // The first entry draws the profile header through the method the fresh shell shares, in the same place as before.
        var shell = ReleaseView(Source("ShellPage.xaml.cs"));
        Assert.Contains("        _settingsReturnHome = false;\n        ShowProfileHeader();\n\n        _rootTabs.Clear();", shell);
        Assert.Equal(2, shell.Split("_ = LoadProfileSubtitleAsync();").Length);
        Assert.Contains("_ = LoadProfileSubtitleAsync();", Section(shell, "private void ShowProfileHeader()", "private async Task LoadProfileSubtitleAsync()"));
    }

    [Fact]
    public void OnlyAShellLeftWithTheSwitchOffDropsOutOfTheCacheAndOnlyBackTakesItsState()
    {
        var shell = Source("ShellPage.xaml.cs");
        var navigatedTo = Section(shell, "protected override async void OnNavigatedTo(", "private void ShowRootTabs(");
        // Ahead of the cached return, so a dropped shell the Frame hands back anyway is rebuilt rather than shown retired.
        var hook = navigatedTo.IndexOf("if (DebugRestoreFreshShell(e.NavigationMode)) return;", Ordinal);
        Assert.True(hook >= 0);
        Assert.True(hook < navigatedTo.IndexOf("if (e.NavigationMode == NavigationMode.Back && _tabs.Count > 0)", Ordinal));
        Assert.Contains("DebugLeave(e);", Section(shell, "protected override void OnNavigatedFrom(", "public void RestoreFocus()"));

        var debug = Source("ShellPage.DebugShellCache.cs");
        var leave = Section(debug, "private void DebugLeave(", "private bool DebugRestoreFreshShell(");
        Assert.True(leave.IndexOf("DebugReentry.Switches.Enabled(\"shell-cache\")) return;", Ordinal)
            < leave.IndexOf("NavigationCacheMode = NavigationCacheMode.Disabled;", Ordinal));
        Assert.Contains("ReferenceEquals(e.Content, this)", leave);
        Assert.Contains("Unloaded += DebugRetireDropped;", leave);
        var restore = Section(debug, "private bool DebugRestoreFreshShell(", "private void DebugRetireDropped(");
        Assert.True(restore.IndexOf("if (mode != NavigationMode.Back)", Ordinal) < restore.IndexOf("DebugShellHandoffs.TakeShell(", Ordinal));
        Assert.Contains("DebugShellHandoffs.Drop();", restore);
        // A shell that was never dropped (switch on) goes on to the cached return untouched; one handed back after it was
        // dropped is cached again and rebuilt.
        Assert.True(restore.IndexOf("else if (_tabs.Count > 0)\n        {\n            return false;\n        }", Ordinal)
            < restore.IndexOf("DebugShellHandoffs.TakeShell(", Ordinal));
        Assert.Contains("NavigationCacheMode = NavigationCacheMode.Required;", Section(restore, "if (_debugDropped)", "else if (_tabs.Count > 0)"));
        Assert.Contains("ShowProfileHeader();", restore);
        // Home's rows are offered only while the fresh shell's own navigation runs.
        Assert.Contains("try { Select(root); }\n            finally { DebugShellHandoffs.OfferHome(null); }", restore);
        var retire = Section(debug, "private void DebugRetireDropped(", "\n}\n#endif");
        Assert.True(retire.IndexOf("if (!_debugDropped || IsLoaded) return;", Ordinal) < retire.IndexOf("UiResidency.RetirePage(this)", Ordinal));
        Assert.Contains("UiResidency.RetirePage(this)", retire);
        Assert.Contains("browse.DebugRetireRails()", retire);

        // navlog times every Back to the shell, cached or fresh.
        var frame = Source(Path.Combine("Services", "PageFrame.xaml.cs"));
        Assert.Contains("DebugServer.RecordShellReturn(fresh: !shell.DebugIsReentry", frame);
        Assert.True(frame.IndexOf("await FocusRetry.WhenSettledAsync(page, cancellation);", Ordinal)
            < frame.IndexOf("DebugServer.RecordShellReturn(", Ordinal));
    }

    [Fact]
    public void HomeIsBuiltFromRowsAlreadyReadAndComesBackAsACachedHomeWould()
    {
        var browse = Source("BrowsePage.xaml.cs");
        var navigated = Section(browse, "protected override async void OnNavigatedTo(", "private async Task LoadAsync(");
        Assert.True(navigated.IndexOf("if (DebugSeedHome()) return;", Ordinal) < navigated.IndexOf("await LoadAsync();", Ordinal));
        // The rails are back before the marquee art asks for the card it shows; they go after Home has been hidden.
        var loaded = Section(browse, "private void OnLoaded(", "private void OnUnloaded(");
        Assert.True(loaded.IndexOf("PlaybackMenus.Restore(ReattachTree);", Ordinal) < loaded.IndexOf("EnsureLandingHero();", Ordinal));
        var unloaded = Section(browse, "private void OnUnloaded(", "public static string LibraryParameter(");
        Assert.True(unloaded.IndexOf("ReleaseBrowsePresentation();", Ordinal) < unloaded.IndexOf("DetachHomeTree();", Ordinal));
        var focus = Section(Source("BrowsePage.Home.cs"), "private async Task RestoreHomeFocusAsync()", "catch (Exception error)");
        Assert.True(focus.IndexOf("RestoreTreeOffsets();", Ordinal) < focus.IndexOf("FocusContent();", Ordinal));

        var tree = Source("BrowsePage.DebugHomeTree.cs");
        var seed = Section(tree, "private bool DebugSeedHome()", "internal int DebugRetireRails()");
        // No read: the dropped Home's rows, primed as ASeededHomeHoldsItsReturnReadBehindFocusAsTheCachedHomeDoes checks.
        Assert.Contains("_homeState.SetRows(home.AvailableRows);", seed);
        Assert.Contains("_homeState.OnShown();\n        _homeState.OnHidden();\n        _homeReturnPending = true;", seed);
        Assert.DoesNotContain("LoadHomeAsync", seed);
        Assert.DoesNotContain("BeginLoad", seed);
        var production = Source("BrowsePage.Tree.cs");
        var detach = Section(production, "private void DetachHomeTree()", "private void DetachTree(");
        Assert.Contains("if (!IsHome || IsLoaded) return;", detach);
        Assert.Contains("DebugReentry.Switches.Enabled(\"home-tree\")) return;", detach);
        Assert.Contains("DetachTree(playback: false);", ReleaseView(detach));
        Assert.DoesNotContain("DebugReentry", ReleaseView(detach));
        Assert.Contains("DetachHomeTree();", ReleaseView(unloaded));
        var reattach = Section(production, "private void ReattachTree()", "private bool RebuildTreeRows(");
        Assert.True(reattach.IndexOf("RebuildTreeRows(IsHome ? _homeState.Rows : saved.Rows, saved.View);", Ordinal)
            < reattach.IndexOf("Rows.ItemsSource = _rows;", Ordinal));
        var release = Section(production, "private int ReleaseTreeRows(bool keepArtwork = false)", "/// <summary>The page starts leaving");
        Assert.Contains("resource.Release()", release);
        Assert.Contains("Rows.ItemsSource = null;", release);
        Assert.Contains("_rows.Clear();", release);
    }

    private static string Source(string name) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start + from.Length, Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    /// <summary>The source as a build without DEBUG_SERVER sees it: debug-server branches out, their #else branches in.</summary>
    internal static string ReleaseView(string source)
    {
        var kept = new List<string>();
        // Per open #if: whether its current branch compiles without DEBUG_SERVER (other conditions count as compiled).
        var open = new Stack<(bool Debug, bool Compiled)>();
        foreach (var line in source.Split('\n'))
        {
            var directive = line.TrimStart();
            if (directive.StartsWith("#if ", Ordinal))
            {
                var condition = directive[4..].Trim();
                open.Push((condition is "DEBUG_SERVER" or "!DEBUG_SERVER", condition != "DEBUG_SERVER"));
            }
            else if (directive.StartsWith("#else", Ordinal))
            {
                var (debug, compiled) = open.Pop();
                open.Push((debug, debug ? !compiled : compiled));
            }
            else if (directive.StartsWith("#endif", Ordinal))
            {
                open.Pop();
            }
            else if (open.All(entry => entry.Compiled))
            {
                kept.Add(line);
            }
        }
        Assert.Empty(open);
        return string.Join("\n", kept);
    }
}
