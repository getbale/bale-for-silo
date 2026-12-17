using Bale.Xbox.Services;
using static System.StringComparison;

namespace Bale.Core.Tests;

/// <summary>
/// The shell return's debug breakdown (docs/ui-memory.md, "Virtualized Home return") and the rail return pieces that
/// outlived the XAML Browse page (Detail's rails, RailView's navlog notes).
/// </summary>
public sealed class HomeRowVirtualizationTests
{
    [Fact]
    public void ReturnBreakdownPhasesAddUpToTheTotal()
    {
        long now = 1_000;
        var timing = new DebugHomeReturnTiming(() => now, frequency: 1_000); // one tick per millisecond
        Assert.Null(timing.Complete(5));

        timing.Begin();
        now = 1_180;
        timing.RecordRowsRebuilt(started: 1_100, realized: 2, total: 12, cards: 40);
        timing.RecordDecode(started: 1_150);
        now = 1_250;
        timing.RecordLayoutPass();
        now = 1_300;
        timing.MarkLoaded();
        now = 1_400;
        timing.MarkPrepareStart();
        now = 1_450;
        timing.RecordLayoutCall(started: 1_400);
        now = 1_470;
        timing.RecordScroll(started: 1_450);
        now = 1_480;
        timing.MarkFocusStart();
        now = 1_500;
        timing.RecordRowBuilt(started: 1_480, cards: 20);
        now = 1_502;
        timing.RecordRailAttach(started: 1_500);
        now = 1_510;
        timing.MarkFocused(containers: 34);
        now = 1_520;
        timing.MarkFocused(containers: 99);
        now = 1_540;
        timing.RecordLayoutCall(started: 1_520);
        timing.MarkPrepareEnd();
        now = 1_600;
        timing.RecordLayoutPass();
        now = 1_700;

        Assert.Equal(
            "total=700ms loaded=300ms wait=100ms prepare=140ms settle=160ms | rowData=100ms(rows=3/12,cards=60) decode=30ms(1) "
            + "layout=70ms(calls=2,passes=2) firstLayout=70ms containers=34 rails=2ms(1) scroll=20ms focus=30ms",
            timing.Complete(700));
        Assert.False(timing.IsActive);
        Assert.Null(timing.Complete(700));

        // A cached return builds nothing; a missing mark reads 0 and the next phase starts earlier.
        timing.Begin();
        now = 1_900;
        Assert.Equal(
            "total=200ms loaded=0ms wait=0ms prepare=0ms settle=200ms | rowData=0ms(rows=0/0,cards=0) decode=0ms(0) "
            + "layout=0ms(calls=0,passes=0) firstLayout=0ms containers=n/a rails=0ms(0) scroll=0ms focus=0ms",
            timing.Complete(200));

        timing.Begin();
        timing.Cancel();
        timing.MarkLoaded();
        Assert.Null(timing.Complete(100));
    }

    [Fact]
    public void TheReturnBreakdownStaysInDebugBuilds()
    {
        // The breakdown is debug-server only, and only the root frame's Back to the shell starts one.
        foreach (var file in new[] { "Services/PageFrame.xaml.cs", "Services/Artwork.cs" })
        {
            var source = Source(file);
            Assert.Contains("DebugHomeReturnTiming", source);
            Assert.DoesNotContain("DebugHomeReturnTiming", DebugShellCacheTests.ReleaseView(source));
        }
        var frame = Source("Services/PageFrame.xaml.cs");
        var navigating = Section(frame, "private void OnNavigating(", "private void OnNavigated(");
        Assert.True(navigating.IndexOf("ReferenceEquals(Window.Current?.Content, this)", Ordinal)
            < navigating.IndexOf("DebugHomeReturnTiming.Shared.Begin();", Ordinal));
        Assert.Contains("DebugHomeReturnTiming.Shared.Complete(elapsedMs)", Source("Services/DebugServer.Navigation.cs"));
    }

    [Fact]
    public void AReturnShowsTheSavedSlotOffsetBeforeItsCardTakesFocusAndDrawsTheFocusTreatment()
    {
        // Rail.cs's slot machinery (holds, drift repair, slot snapshots) is gone: every card row is a rail view (phase 7).
        var rail = Source("Services/Rail.cs");
        foreach (var gone in new[] { "SlotLayout", "_place", "_hold", "_driftRepairs", "TrySetSlotOffset(", "ScrollToSlot(", "CaptureSlotOffset(", "Depart(" })
            Assert.DoesNotContain(gone, rail);
        Assert.False(File.Exists(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services", "RailSlotHold.cs")));
        // Chips and stock lists still pin and centre on focus.
        var gotFocus = Section(rail, "private void OnGotFocus(", "private void OnLostFocus(");
        Assert.Contains("if (Pin) PinToStart(element);", gotFocus);
        Assert.Contains("else if (Center) CenterOn(element);", gotFocus);
        // Detail's rails are rail views: their offsets are the model's, so nothing departs per row.
        Assert.DoesNotContain(".Depart();", Source("DetailPage.Sections.cs"));
        Assert.Contains("RestoreDetailRailPositions(saved.TreeView.Cards);", Source("DetailPage.Sections.cs"));
        Assert.Contains("rail.PlaceAt(position", Source("DetailPage.Memory.cs"));
        // The return's numbers reach navlog ("rail") in debug-server builds only.
        var railView = Source("Controls/RailView.cs");
        Assert.Contains("DebugNote(", railView);
        Assert.DoesNotContain("DebugNote(", DebugShellCacheTests.ReleaseView(railView));
        Assert.Contains("DebugNavigationHistory.Shared.Add(\"rail\", line);", railView);
    }

    private static string Source(string path) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start + from.Length, Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }
}
