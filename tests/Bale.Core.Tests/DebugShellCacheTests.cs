using Bale.Core.Browse;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The re-entry experiment "shell-cache" (docs/ui-memory.md, "Fresh shell and Home tree"): the hand-over rules and the
/// Home state a seeded page starts from run here; the pages compile only on Windows, so their wiring is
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
            selected, search, settings, PersonalReturnToProfile: false, LibrariesWithCollections: null);

    [Fact]
    public void ShellCacheDefaultsOn()
    {
        var names = DebugReentrySwitches.Names.Split('|');
        Assert.Contains("shell-cache", names);
        var switches = new DebugReentrySwitches();
        Assert.True(switches.Enabled("shell-cache"));
        Assert.EndsWith("shell-cache=on playback-teardown=on", switches.Describe());
        Assert.True(switches.TryApply(new Dictionary<string, string> { ["shell-cache"] = "off" }));
        Assert.EndsWith("shell-cache=off playback-teardown=on", switches.Describe());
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

            // A newer departure replaces the old one; Drop (any shell navigation but Back) clears it.
            DebugShellHandoffs.Leave(handoff);
            Assert.True(DebugShellHandoffs.Pending);
            DebugShellHandoffs.Leave(null);
            Assert.False(DebugShellHandoffs.Pending);
            DebugShellHandoffs.Leave(handoff);
            DebugShellHandoffs.Drop();
            Assert.False(DebugShellHandoffs.Pending);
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
        // A Home seeded with the same rows without a read, then shown and hidden as the dropped page was.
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
        foreach (var file in new[] { "ShellPage.xaml.cs", Path.Combine("Services", "PageFrame.xaml.cs") })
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
        Assert.Equal(2, shell.Split("_ = RefreshProfileRowAsync();").Length);
        Assert.Contains("_ = RefreshProfileRowAsync();", Section(shell, "private void ShowProfileHeader()", "private async Task RefreshProfileRowAsync()"));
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
        var retire = Section(debug, "private void DebugRetireDropped(", "\n}\n#endif");
        Assert.True(retire.IndexOf("if (!_debugDropped || IsLoaded) return;", Ordinal) < retire.IndexOf("UiResidency.RetirePage(this)", Ordinal));
        Assert.Contains("UiResidency.RetirePage(this)", retire);

        // navlog times every Back to the shell, cached or fresh.
        var frame = Source(Path.Combine("Services", "PageFrame.xaml.cs"));
        Assert.Contains("DebugServer.RecordShellReturn(fresh: !shell.DebugIsReentry", frame);
        Assert.True(frame.IndexOf("await FocusRetry.WhenSettledAsync(page, cancellation);", Ordinal)
            < frame.IndexOf("DebugServer.RecordShellReturn(", Ordinal));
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
