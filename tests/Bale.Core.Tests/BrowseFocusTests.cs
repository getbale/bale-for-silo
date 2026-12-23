using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

public class BrowseFocusTests
{
    /// <summary>A landing with these rows; a featured one has no Explore all.</summary>
    private static LandingRows Landing(params (string Id, string Type, bool Featured, object[] Items)[] rows) => new(BaleCorePage.OpenSections(
        JsonSerializer.SerializeToUtf8Bytes(new
        {
            sections = rows.Select(row => new { id = row.Id, title = "Row " + row.Id, section_type = row.Type, featured = row.Featured, items = row.Items }),
        }), new("https://silo.example", null, true, "show", null)), incomplete: false, digest: null);

    private static (string, string, bool, object[]) Row(string id, params string[] items) =>
        (id, "recently_added", true, items.Select(item => (object)new { content_id = item, type = "movie" }).ToArray());

    private static (int, int)? Focus(BrowseReturnTarget? target, params (string, string, bool, object[])[] rows)
    {
        using var landing = Landing(rows);
        return landing.Focus(target);
    }

    [Fact]
    public void AContinueWatchingCardFollowsItsSeriesWhenTheNextEpisodeReplacesIt()
    {
        // Android 45a869871: progress rows key an episode by its series, so the advanced show keeps focus even
        // after it moves to the front of the row.
        static object Episode(string id, string series) => new { content_id = id, type = "episode", series_id = series };
        using var before = Landing(("cw", "continue_watching", false, [Episode("a1", "a"), Episode("b4", "b")]));
        var target = before.Target(0, 1);
        Assert.NotNull(target);
        Assert.Equal((0, 0), Focus(target, ("cw", "continue_watching", false, [Episode("b5", "b"), Episode("a1", "a")])));

        // Ordinary rows still key by content.
        using var recent = Landing(Row("recent", "m1"));
        Assert.Equal("m1", recent.Target(0, 0)!.ItemId);
        var row = new MediaRow("cw", "Continue Watching", "continue_watching", false, CardShape.Landscape, []);
        var card = new MediaCard("b4", "episode", "b4", null, null, null, null, null, null, null, null, null, "b", [], null, null, null);
        Assert.Equal(target.ItemId, BrowseFocus.CardKey(row, card));
        Assert.Equal("b4", BrowseFocus.CardKey(row with { SectionType = "recently_added" }, card));
    }

    [Fact]
    public void RowAndCardReorderingFollowsIdentityWithinTheOriginalSection() =>
        Assert.Equal((1, 0), Focus(new("recent", "m3", 0, 2), Row("progress", "m3"), Row("recent", "m3", "m2", "m1")));

    [Fact]
    public void RemovingACardUsesItsNearestSurvivingSlotNotACopyInAnotherRow() =>
        Assert.Equal((1, 1), Focus(new("recent", "m3", 1, 2), Row("progress", "m3"), Row("recent", "m1", "m2")));

    [Fact]
    public void RemovingASectionClampsIndicesWithoutFollowingAnOverlappingTitle() =>
        Assert.Equal((0, 2), Focus(new("progress", "m3", 4, 2), Row("recent", "m3", "m2", "m1")));

    [Fact]
    public void EmptyRowsAndDuplicateCardsUseTheRenderedCoordinateSpace() =>
        Assert.Equal((0, 1), Focus(new("recent", "m2", 0, 1), Row("empty"), Row("recent", "m1", "m1", "m2")));

    [Fact]
    public void ExploreAllRemainsTheTargetWhenTheRowChangesLength()
    {
        var row = Row("recent", "m1", "m2", "m3");
        Assert.Equal((0, 3), Focus(new("recent", BrowseFocus.ExploreAllKey, 0, 1), row with { Item3 = false }));
        Assert.Equal((0, 2), Focus(new("recent", BrowseFocus.ExploreAllKey, 0, 3), row));
    }

    [Fact]
    public void EmptyFeedHasNoTargetAndNewEntryStartsAtTheFirstCard()
    {
        Assert.Null(Focus(new("recent", "m1", 0, 0)));
        // Null is the first row's own card.
        Assert.Null(Focus(null, Row("recent", "m1")));
    }

    [Fact]
    public void FocusComesBackToTheRememberedCardOrExploreAll()
    {
        using var landing = Landing(Row("a", "a1", "a2"), Row("b", "b1", "b2", "b3") with { Item3 = false });
        var target = landing.Target(1, 2);
        Assert.Equal(new BrowseReturnTarget("b", "b3", 1, 2), target);
        // The row moved up and gained a card in front: focus follows the card.
        Assert.Equal((0, 3), Focus(target, Row("b", "b0", "b1", "b2", "b3")));
        Assert.Equal(BrowseFocus.ExploreAllKey, landing.Target(1, 3)!.ItemId);
        Assert.Null(landing.Target(0, 2));
    }

    [Fact]
    public void ATitleMovedToTheFrontAfterPlaybackKeepsFocusAndIsScrolledIntoView()
    {
        // Continue Watching puts the title just played first; focus follows it by identity...
        Assert.Equal((0, 0), Focus(new("continue_watching", "m8", 0, 7), Row("continue_watching", "m8", "m1", "m2", "m3", "m4", "m5", "m6", "m7", "m9")));
        var source = (string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name));
        // Rail.Reveal stays for the stock rails other pages keep (Settings pickers, Requests).
        var rail = source(Path.Combine("Services", "Rail.cs"));
        Assert.DoesNotContain("_slotLayout", rail);
        Assert.Contains("view.ScrollIntoView(item, ScrollIntoViewAlignment.Leading);", rail);
        // A recycled container keeps its old Content: the live container comes from the list, never a panel scan.
        Assert.Contains("_list.ContainerFromItem(item) is DependencyObject container && Containers().Contains(container)", rail);
        Assert.DoesNotContain("Containers().FirstOrDefault(container => ReferenceEquals(ItemOf(container), item))", rail);
    }
}
