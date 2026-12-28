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
    public void WhoIsDrawnLetsGoOfFocusThatHasMovedOn()
    {
        // XAML raises its events after the change: what counts is where focus is by then (OV-3).
        var focus = Source("Services", "PagesWindow.Focus.cs");
        Assert.Contains("element.GotFocus += (_, _) => TellFocus();", focus);
        Assert.Contains("element.LostFocus += (_, _) => TellFocus();", focus);
        Assert.Contains("bale_app_window_focus(_element!.HasFocus ? 1 : 0);", focus);
    }

    [Fact]
    public void DropdownsFloatOverContentWithoutADarkeningLayer()
    {
        var theme = Markup("Themes", "Skyline.xaml");
        Assert.DoesNotContain(theme.Root!.Elements(), resource => (string?)resource.Attribute(Xaml + "Key") == "SkylineScrimDropdown");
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
