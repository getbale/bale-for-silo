using System.Xml.Linq;

namespace Bale.Core.Tests;

public sealed class TopMenuDropdownWiringTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";

    private static string Source(params string[] path) =>
        File.ReadAllText(Path.Combine([AppContext.BaseDirectory, "xbox-src", .. path]));

    private static XDocument Markup(params string[] path) =>
        XDocument.Load(Path.Combine([AppContext.BaseDirectory, "xbox-xaml", .. path]));

    [Fact]
    public void TheBarLetsGoOfFocusThatHasMovedOn()
    {
        // XAML gives the focus of a closing dialog to the bar and raises its event later, when the page has focus back (OV-3).
        var shell = Source("ShellPage.xaml.cs");
        Assert.Contains("private void TellFocus() => _rust?.SetFocused(BarHasFocus);", shell);
        Assert.Contains("private bool BarHasFocus => ReferenceEquals(FocusManager.GetFocusedElement(), RustShellFocus);", shell);
        Assert.Contains("RustShellFocus.GotFocus += (_, _) => TellFocus();", shell);
    }

    [Fact]
    public void DropdownsFloatOverContentWithoutADarkeningLayer()
    {
        var root = Markup("ShellPage.xaml").Descendants(Ui + "Grid")
            .Single(grid => (string?)grid.Attribute(Xaml + "Name") == "Root");
        Assert.DoesNotContain(root.Elements(), layer => (string?)layer.Attribute(Xaml + "Name") == "PanelScrim");
        var theme = Markup("Themes", "Skyline.xaml");
        Assert.DoesNotContain(theme.Root!.Elements(), resource => (string?)resource.Attribute(Xaml + "Key") == "SkylineScrimDropdown");
        Assert.All(new[] { "ShellPage.xaml.cs", "ShellPage.Requests.cs" },
            file => Assert.DoesNotContain("PanelScrim", Source(file)));
    }

    [Fact]
    public void BothMenusWireTheTvOsTransitionForOpeningAndClosing()
    {
        // TVMainTabView.swift:805-822 and SiloTheme.swift:243,247: native/bale-ui runs the 120 ms ease-out open and close
        // from the resting scale 0.96 around the tab.
        var motion = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale_ui_pieces.rs.txt"));
        Assert.Contains("const MOTION_MS: u64 = 120;", motion);
        Assert.Contains("const RESTING: f32 = 0.96;", motion);
    }
}
