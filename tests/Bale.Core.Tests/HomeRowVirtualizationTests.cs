using static System.StringComparison;

namespace Bale.Core.Tests;

/// <summary>
/// The rail return pieces that outlived the XAML Browse page.
/// </summary>
public sealed class HomeRowVirtualizationTests
{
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
        Assert.Contains("view.ScrollIntoView(item, ScrollIntoViewAlignment.Leading);", rail);
        // A recycled container keeps its old Content: the live container comes from the list, never a panel scan.
        Assert.Contains("_list.ContainerFromItem(item) is DependencyObject container && Containers().Contains(container)", rail);
        Assert.DoesNotContain("Containers().FirstOrDefault(container => ReferenceEquals(ItemOf(container), item))", rail);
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
