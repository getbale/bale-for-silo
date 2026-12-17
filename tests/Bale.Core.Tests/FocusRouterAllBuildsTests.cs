namespace Bale.Core.Tests;

/// <summary>
/// The focus router, Home focus memory and their page wiring are part of every build (docs/rust-port.md "Rail model
/// (phase 4: all builds)"): read each file as the shipping build compiles it, with DEBUG_SERVER regions removed.
/// </summary>
public sealed class FocusRouterAllBuildsTests
{
    [Theory]
    [InlineData("Services/XamlFocusRouter.cs", "internal static bool TryDirection(Frame frame, KeyRoutedEventArgs e)")]
    [InlineData("Services/XamlFocusRouter.cs", "internal static FocusRouteKind? TryBack(Frame frame)")]
    [InlineData("BrowsePage.FocusMemory.cs", "private void MoveStoredHomeFocus(")]
    [InlineData("BrowsePage.FocusRouter.cs", "internal IEnumerable<XamlFocusRouter.Binding> RouterRows(")]
    [InlineData("CalendarPage.FocusRouter.cs", "FocusMap.Calendar(topBar.Zone")]
    [InlineData("CalendarPage.FocusRouter.cs", "_cardMenu.RouterOverlay()")]
    [InlineData("ShellPage.FocusRouter.cs", "RoutesLandingFocus => ContentFrame.Content is BrowsePage or CalendarPage")]
    [InlineData("ShellPage.FocusRouter.cs", "calendar.RouterMap(topBar, source)")]
    [InlineData("DetailPage.FocusRouter.cs", "internal FocusRoute? RouteFocus(")]
    [InlineData("DetailPage.FocusRouter.cs", "XamlFocusRouter.RailZone(FocusMap.Episodes, _episodesRail")]
    [InlineData("ShellPage.FocusRouter.cs", "internal FocusRoute? RouteLandingFocus(")]
    [InlineData("ShellPage.FocusRouter.cs", "internal FocusMemory HomeFocusMemory")]
    [InlineData("App.xaml.cs", "XamlFocusRouter.TryDirection(frame, e)")]
    [InlineData("App.xaml.cs", "var route = XamlFocusRouter.TryBack(frame);")]
    [InlineData("App.xaml.cs", "shell.NoteLandingFocusInput();")]
    [InlineData("ShellPage.xaml.cs", "browse.GuardStoredHomeFocus(args)")]
    [InlineData("ShellPage.xaml.cs", "HomeFocusMemory = new();")]
    [InlineData("BrowsePage.xaml.cs", "_homeFocusMemory = shell.HomeFocusMemory;")]
    [InlineData("BrowsePage.RailView.cs", "view.SuppressEntryRedirect = () => IsHome;")]
    [InlineData("Services/CardMenuHost.cs", "internal XamlFocusRouter.Binding? RouterOverlay()")]
    [InlineData("Controls/SkylineModalDialog.xaml.cs", "internal XamlFocusRouter.Binding RouterActions()")]
    [InlineData("Controls/OverlayMenuPanel.xaml.cs", "internal XamlFocusRouter.Binding RouterZone(string id)")]
    public void ShippingBuildCompilesTheRouter(string file, string expected) =>
        Assert.Contains(expected, ShippingSource(file));

    [Fact]
    public void DebugReadoutsStayDebugOnly()
    {
        var router = ShippingSource("Services/XamlFocusRouter.cs");
        Assert.DoesNotContain("DescribeMemory", router);
        Assert.DoesNotContain("TrackHome", router);
        Assert.DoesNotContain("DebugNavigationHistory", ShippingSource("BrowsePage.FocusMemory.cs"));
        Assert.DoesNotContain("TrackHome", ShippingSource("ShellPage.xaml.cs"));
    }

    [Fact]
    public void TheSwitchAndTheLegacyHomeReturnAreGone()
    {
        var router = Source("Services/XamlFocusRouter.cs");
        Assert.DoesNotContain("DebugFocusRouter", router);
        Assert.DoesNotContain("SetEnabled", router);
        Assert.DoesNotContain("static bool Enabled", router);
        Assert.DoesNotContain("/focus-router", Source("Services/DebugServer.cs"));
        Assert.DoesNotContain("focus-router", File.ReadAllText(Path.Combine(RepoRoot(), "scripts", "bale-debug.sh")));
        Assert.DoesNotContain("UsesHomeFocusMemory", Source("BrowsePage.FocusMemory.cs"));
        Assert.DoesNotContain("HomeFocusSwitchChanged", Source("BrowsePage.FocusMemory.cs"));
        Assert.DoesNotContain("LandingFocusSwitchChanged", Source("ShellPage.FocusRouter.cs"));
        // Home's read applies the focus store only; the index-based RestoreCardFocus stays for the other landings.
        var home = Source("BrowsePage.Home.cs");
        Assert.DoesNotContain("RestoreCardFocus(", home);
        Assert.DoesNotContain("RememberedTarget()", home);
        Assert.DoesNotContain("_returnPinsRow", Source("BrowsePage.Tree.cs"));
    }

    [Fact]
    public void ShippingViewDropsDebugRegions()
    {
        const string source = "a\n#if DEBUG_SERVER\nb\n#if X\nc\n#endif\n#else\nd\n#endif\ne\n#if !DEBUG_SERVER\nf\n#endif";
        Assert.Equal("a\nd\ne\nf\n", Shipping(source));
    }

    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));

    private static string ShippingSource(string path) => Shipping(Source(path));

    private static string RepoRoot()
    {
        for (var directory = new DirectoryInfo(AppContext.BaseDirectory); directory is not null; directory = directory.Parent)
            if (File.Exists(Path.Combine(directory.FullName, "scripts", "bale-debug.sh"))) return directory.FullName;
        throw new DirectoryNotFoundException("repository root");
    }

    /// <summary>The lines a build without DEBUG_SERVER compiles (other symbols count as defined; directives dropped).</summary>
    internal static string Shipping(string source)
    {
        var skip = new Stack<bool>();
        var output = new System.Text.StringBuilder();
        foreach (var raw in source.Split('\n'))
        {
            var line = raw.TrimEnd('\r');
            var directive = line.Trim();
            if (directive.StartsWith("#if", StringComparison.Ordinal))
            {
                skip.Push(directive == "#if DEBUG_SERVER");
                continue;
            }
            if (directive.StartsWith("#else", StringComparison.Ordinal))
            {
                skip.Push(!skip.Pop());
                continue;
            }
            if (directive.StartsWith("#endif", StringComparison.Ordinal))
            {
                skip.Pop();
                continue;
            }
            if (!skip.Contains(true)) output.Append(line).Append('\n');
        }
        return output.ToString();
    }
}
