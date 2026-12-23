using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class CalendarGridWiringTests
{
    private static RailSlotLayout Slots => RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Wide);

    [Fact]
    public void CalendarUsesTheWideSlotsAndRecordsFocusByDay()
    {
        Assert.Equal((201d, 113d, 4), (Slots.CardWidth, Slots.CardHeight, Slots.VisibleSlots));
        var page = Source("CalendarPage.xaml.cs");
        Assert.Contains("_return = (release.ContentId, index);", page);
        Assert.Contains("month.Find(day, id, index)", page);
    }

    [Fact]
    public void TheShellRoutesCalendarWithoutAPageKeyHandler()
    {
        var shell = Source("ShellPage.FocusRouter.cs");
        Assert.Contains("RoutesLandingFocus => ContentFrame.Content is CalendarPage;", shell);
        Assert.Contains("calendar?.RustOwnsFocus(source) == true", shell);
        Assert.Contains("calendar?.RouteCalendarOverlay(source, input)", shell);
        Assert.DoesNotContain("PreviewKeyDown", Source("CalendarPage.xaml.cs"));
        Assert.DoesNotContain("PreviewKeyDown", Source("CalendarPage.FocusRouter.cs"));
    }

    /// <summary>Narrator reads the button's name as focus comes back to it: the new filter's, not the old one's.</summary>
    [Fact]
    public void TheFilterButtonHasItsNewNameBeforeFocusReturnsToIt()
    {
        var source = Source("CalendarPage.Filter.cs");
        var choose = source[source.IndexOf("private void ChooseFilter", StringComparison.Ordinal)..];
        var named = choose.IndexOf("UpdateStrip();", StringComparison.Ordinal);
        var focused = choose.IndexOf("CloseFilter();", StringComparison.Ordinal);
        Assert.InRange(named, 0, focused);
    }

    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));
}
