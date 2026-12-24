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
    public void ForYouLayoutAndFocusOrderMatchTheTvOsRows()
    {
        // TVTopMenuBar.swift:1220-1241: the rows as data, in this order; the model counts them, Rust draws them by kind.
        var forYou = Source("ShellPage.ForYou.cs");
        Assert.Contains("[(\"watchlist\", \"Watchlist\"), (\"favorites\", \"Favorites\"), (\"recommendations\", \"Recommendations\")]", forYou);
        var keys = Source("ShellPage.RustKeys.cs");
        Assert.Contains("ForYouRows.Select(row => new ShellRow(row.Title, () => ChooseForYou(row.Kind)))", keys);
        Assert.Contains("_shellModel.SetRows(ForYouRows.Length, 0, 0)", keys);
        var pieces = Source("ShellPage.RustPieces.cs");
        Assert.Contains("foreach (var (kind, title) in ForYouRows)", pieces);
        Assert.Contains("json.WriteString(\"kind\", kind);", pieces);
        Assert.DoesNotContain("ForYouSelector", Markup("ShellPage.xaml").ToString());
    }

    [Fact]
    public void TheBarLetsGoOfFocusThatHasMovedOn()
    {
        // XAML gives the focus of a closing dialog to the bar and raises its event later, when the page has focus back (OV-3).
        var keys = Source("ShellPage.RustKeys.cs");
        var handler = keys[keys.IndexOf("private void OnShellHostFocus(", StringComparison.Ordinal)..];
        handler = handler[..handler.IndexOf("private void OnShellHostBlur(", StringComparison.Ordinal)];
        var check = handler.IndexOf("if (!ShellHasFocus) return;", StringComparison.Ordinal);
        Assert.InRange(check, 0, handler.IndexOf("EnterShell(", StringComparison.Ordinal));
    }

    [Fact]
    public void DropdownsFloatOverContentWithoutADarkeningLayer()
    {
        var root = Markup("ShellPage.xaml").Descendants(Ui + "Grid")
            .Single(grid => (string?)grid.Attribute(Xaml + "Name") == "Root");
        Assert.DoesNotContain(root.Elements(), layer => (string?)layer.Attribute(Xaml + "Name") == "PanelScrim");
        var theme = Markup("Themes", "Skyline.xaml");
        Assert.DoesNotContain(theme.Root!.Elements(), resource => (string?)resource.Attribute(Xaml + "Key") == "SkylineScrimDropdown");
        Assert.All(new[] { "ShellPage.xaml.cs", "ShellPage.ForYou.cs", "ShellPage.Library.cs" },
            file => Assert.DoesNotContain("PanelScrim", Source(file)));
    }

    [Fact]
    public void BothMenusWireTheTvOsTransitionForOpeningAndClosing()
    {
        // TVMainTabView.swift:805-822 and SiloTheme.swift:243,247: native/bale-ui runs the 120 ms ease-out open and close
        // from the resting scale 0.96 around the tab; the shell sends whether a menu is open and where its tab is.
        var motion = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale_ui_pieces.rs.txt"));
        Assert.Contains("const MOTION_MS: u64 = 120;", motion);
        Assert.Contains("const RESTING: f32 = 0.96;", motion);

        var shell = Source("ShellPage.xaml.cs");
        Assert.Contains("_libraryMenuOpen = false;", shell);
        Assert.Contains("_forYouMenuOpen = false;", shell);
        Assert.Contains("_libraryMenuOpen = true;", Source("ShellPage.Library.cs"));
        Assert.Contains("_forYouMenuOpen = true;", Source("ShellPage.ForYou.cs"));
        var pieces = Source("ShellPage.RustPieces.cs");
        Assert.Contains("json.WriteBoolean(\"animate\", new UISettings().AnimationsEnabled);", pieces);
        Assert.Contains("json.WriteNumber(\"center_x\", Math.Round(at.CenterX, 2));", pieces);
        Assert.DoesNotContain("TopMenuPanelMotion", shell);
    }

    [Fact]
    public void MultipleLibrariesShowBothColumnsAtOpen()
    {
        // TVCascadeSelector.swift: several libraries show the sections column at once, hung from the current library.
        var library = Source("ShellPage.Library.cs");
        Assert.Contains("_cascadeSingle = tab.Libraries.Count == 1;", library);
        Assert.Contains("if (!_cascadeSingle && LibraryCascadeEntryRow() is >= 0 and var entry) AnchorLibraryFlyout(entry);", library);
        Assert.Contains("Interval = TimeSpan.FromMilliseconds(150)", library);
        var pieces = Source("ShellPage.RustPieces.cs");
        Assert.Contains("json.WriteString(\"section_header\", single ? string.Empty : _cascadeSectionHeader);", pieces);
        Assert.Contains("json.WriteNumber(\"anchor\", Math.Max(0, _cascadeAnchor));", pieces);
    }
}
