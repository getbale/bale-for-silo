using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class FocusMemoryTests
{
    private static readonly RailSlotLayout Slots = RailSlotLayout.HomeLandscape;

    [Fact]
    public void BackFollowsTheCardByIdentityAndKeepsItsSlot()
    {
        var memory = new FocusMemory();
        memory.RememberRail("other", "a", 1, 1, Slots, focused: true);
        memory.RememberRail("recent", "c", 2, 2, Slots, focused: true);

        // Detail is open while the focused card moves.
        Assert.Equal("recent", memory.FocusedZone);
        Assert.Equal(new FocusMemoryPosition(4, 2, 2 * Slots.Pitch), memory.ResolveRail("recent", ["a", "b", "d", "e", "c", "f"], Slots));
        Assert.Equal(new FocusMemoryPosition(1, 1, 0), memory.ResolveRail("other", ["c", "a"], Slots));
        Assert.Equal(new FocusMemoryItem("c", 2, 2), memory.Zones["recent"]);
    }

    [Fact]
    public void RemovedItemUsesItsOldIndexClampedToTheEnd()
    {
        var memory = new FocusMemory();
        memory.RememberRail("recent", "c", 2, 2, Slots, focused: true);
        Assert.Equal(new FocusMemoryPosition(2, 2, 0), memory.ResolveRail("recent", ["a", "b", "d"], Slots));
        Assert.Equal(new FocusMemoryPosition(1, 1, 0), memory.ResolveRail("recent", ["a", "b"], Slots));
        Assert.Null(memory.ResolveRail("recent", [], Slots));
    }

    [Fact]
    public void BackTwiceAndTabSwitchLeaveAnEntrysMemoryAvailable()
    {
        var entry = new FocusMemory();
        var otherPage = new FocusMemory();
        string[] cards = ["a", "b"];
        entry.RememberRail("shared", "b", 1, 1, Slots, focused: true);

        // The other page uses the same rail ID, including if it was pushed twice.
        otherPage.RememberRail("shared", "a", 0, 0, Slots, focused: true);
        Assert.Equal(0, otherPage.ResolveRail("shared", cards, Slots)?.Index);
        for (var i = 0; i < 2; i++)
        {
            Assert.Equal("shared", entry.FocusedZone);
            var restored = entry.ResolveRail("shared", cards, Slots)!.Value;
            Assert.Equal(1, restored.Index);
            entry.RememberRail("shared", cards[restored.Index], restored.Index, restored.Slot, Slots, focused: true);
        }
    }
}
