using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class CalendarGridWiringTests
{
    private static RailSlotLayout Slots => RailSlotLayout.FromTokens(LayoutTokens.Xbox, LayoutTokens.Xbox.Wide);

    private static string[] Ids(params int[] numbers) => numbers.Select(number => "e" + number).ToArray();

    [Fact]
    public void DayZonesAreTheDayItself_RT_2()
    {
        Assert.Equal("day:2026-12-03", CalendarFocus.DayZone(new DateOnly(2026, 12, 3)));
        Assert.NotEqual(CalendarFocus.DayZone(new DateOnly(2026, 12, 3)), CalendarFocus.DayZone(new DateOnly(2026, 12, 4)));
    }

    [Fact]
    public void ReturnFindsTheCardById_RT_3()
    {
        var layout = Slots;
        var memory = new FocusMemory();
        var zone = CalendarFocus.DayZone(new DateOnly(2026, 12, 3));
        memory.RememberRail(zone, "e9", 9, 1, layout, focused: true);

        // The day's events were re-read and two earlier ones are gone: the card is followed by id, in its slot.
        var position = memory.ResolveRail(zone, Ids(0, 1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13), layout);
        Assert.Equal(7, position?.Index);
        Assert.Equal(zone, memory.FocusedZone);
    }

    [Fact]
    public void ReturnToAGoneCardUsesItsIndexHint_RT_3_FR_7()
    {
        var layout = Slots;
        var memory = new FocusMemory();
        var zone = CalendarFocus.DayZone(new DateOnly(2026, 12, 3));
        memory.RememberRail(zone, "e2", 2, 2, layout, focused: true);

        Assert.Equal(2, memory.ResolveRail(zone, Ids(0, 1, 3, 4), layout)?.Index);
        Assert.Null(memory.ResolveRail(CalendarFocus.DayZone(new DateOnly(2026, 12, 4)), Ids(0, 1), layout));
    }

    [Fact]
    public void CalendarUsesTheSharedWideMediaGridAndRecordsFocusByDay()
    {
        Assert.Equal((201d, 113d, 4), (Slots.CardWidth, Slots.CardHeight, Slots.VisibleSlots));
        var page = Source("CalendarPage.xaml.cs");
        Assert.Contains("MediaGrid.Attach(Releases, _cards, MediaGridSpec.Calendar, routed: true)", page);
        Assert.Contains("_memory.RememberRail(CalendarFocus.DayZone(_selectedDay)", page);
        Assert.Contains("_memory.ResolveRail(CalendarFocus.DayZone(_selectedDay)", page);
        Assert.Contains("_grid.FocusAt(target, animate: false)", page);
        var xaml = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", "CalendarPage.xaml"));
        Assert.Contains("Style=\"{StaticResource SkylineMediaGridStyle}\"", xaml);
    }

    [Fact]
    public void TheShellRoutesCalendarWithoutAPageKeyHandler()
    {
        var shell = Source("ShellPage.FocusRouter.cs");
        Assert.Contains("RoutesLandingFocus => ContentFrame.Content is CalendarPage;", shell);
        Assert.Contains("XamlFocusRouter.Apply(map, bindings, source, input, overlay,", shell);
        Assert.Contains("calendar?.RouterCardOverlay", shell);
        Assert.DoesNotContain("PreviewKeyDown", Source("CalendarPage.xaml.cs"));
        Assert.DoesNotContain("PreviewKeyDown", Source("CalendarPage.FocusRouter.cs"));
    }

    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));
}
