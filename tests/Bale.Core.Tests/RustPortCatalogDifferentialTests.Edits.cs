using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

// The card menu's edits: LandingCard.WithPlayed, LandingRowsReference.Remove and the rule of the C# page's Replace.
public sealed partial class RustPortCatalogDifferentialTests
{
    /// <summary>
    /// Every card of the title takes the change. Unlike Replace, which puts the pressed card itself into every row, each
    /// card keeps the art of its own row.
    /// </summary>
    private static List<LandingRow> Changed(IReadOnlyList<LandingRow> rows, string id, Func<LandingCard, LandingCard> change) =>
        rows.Select(row => row with { Cards = row.Cards.Select(card => card.Card.ContentId == id ? change(card) : card).ToList() }).ToList();

    private static LandingCard With(LandingCard card, ItemFlags flags) => card with { Card = card.Card with { Flags = flags } };

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void RandomEditsGiveTheSamePages(int seed)
    {
        var rng = new Random(33000 + seed);
        var answers = new CatalogAnswerGenerator(rng);
        for (var i = 0; i < 300; i++)
        {
            var sections = RandomCase(rng, answers);
            var before = sections.Expected();
            if (before.Count == 0) continue;
            using var page = sections.Open();
            for (var edits = 0; edits < 3; edits++)
            {
                int row = rng.Next(before.Count), column = rng.Next(before[row].Cards.Count);
                var pressed = before[row].Cards[column].Card;
                var flags = new ItemFlags(rng.Next(2) == 0, rng.Next(2) == 0, rng.Next(2) == 0);
                var clear = rng.Next(2) == 0;

                using var edited = page.WithFlags(new(pressed.ContentId, flags.InWatchlist, flags.IsFavorite, flags.Played, clear));
                var expected = Changed(before, pressed.ContentId, card => With(clear ? card.WithPlayed(flags.Played) : card, flags));
                AssertSameRows(expected, edited);
                AssertSameLanding(expected, edited, null);

                using var dismissed = edited.WithoutDismissed(edited, row, column);
                AssertSameRows(LandingRowsReference.Remove(expected, expected[row].Cards[column].Card), dismissed);
                // Pressed in one set of rows, dismissed from another.
                using var later = edited.WithoutDismissed(page, row, column);
                AssertSameRows(LandingRowsReference.Remove(expected, pressed), later);
            }
            AssertSameRows(before, page);
        }
    }

    [Fact]
    public void RestoreGivesTheCardsOfOneTitleBack()
    {
        const string Json = """
            {"sections": [
             {"id": "cw", "section_type": "continue_watching", "items": [
              {"content_id": "a", "type": "movie", "backdrop_url": "/a-wide.jpg", "poster_url": "/a.jpg", "position_seconds": 5, "duration_seconds": 10},
              {"content_id": "b", "type": "movie"}]},
             {"id": "new", "section_type": "genre", "items": [{"content_id": "a", "type": "movie", "poster_url": "/a.jpg"}]}]}
            """;
        var sections = new SectionsCase(Json);
        var before = sections.Expected();
        using var page = sections.Open();
        using var watched = page.WithFlags(new("a", false, false, true, true));
        using var both = watched.WithFlags(new("b", true, false, false, false));
        using var restored = both.WithCardsFrom(page, "a");
        // Each card of the title is its own row's again, and the other title keeps its change.
        AssertSameRows(Changed(before, "b", card => With(card, new(true, false, false))), restored);
        // The page restored from may lack the row, or the title.
        using var other = new SectionsCase(Section("genre", """{"content_id": "a", "title": "Other"}""")).Open();
        using var moved = page.WithCardsFrom(other, "a");
        Assert.All(new[] { moved.Card(0, 0), moved.Card(1, 0) }, card => Assert.Equal("Other", card!.Title));
        using var untouched = page.WithCardsFrom(other, "b");
        AssertSameRows(before, untouched);
    }

    [Fact]
    public void ADismissalTakesTheShowFromTheProgressRowsOnly()
    {
        const string Json = """
            {"sections": [
             {"id": "cw", "section_type": "continue_watching", "total_count": 3, "items": [
              {"content_id": "e1", "type": "episode", "series_id": "s", "progress_updated_at": "2026-12-01T10:00:00Z"},
              {"content_id": "m", "type": "movie", "progress_updated_at": "2026-12-01T10:00:00Z"}, {"content_id": "x", "type": "movie"}]},
             {"id": "nu", "section_type": "next_up", "items": [{"content_id": "e2", "type": "episode", "series_id": "s"}]},
             {"id": "new", "section_type": "genre", "items": [{"content_id": "s", "type": "series"}, {"content_id": "e1", "type": "episode", "series_id": "s"}]}]}
            """;
        var sections = new SectionsCase(Json);
        var before = sections.Expected();
        using var page = sections.Open();
        void Leaves(int row, int column, params string[] cards)
        {
            using var after = page.WithoutDismissed(page, row, column);
            var pressed = row < before.Count && column < before[row].Cards.Count ? before[row].Cards[column].Card : null;
            AssertSameRows(pressed is null ? before : LandingRowsReference.Remove(before, pressed), after);
            Assert.Equal(cards, after.Rows().Select((shown, index) =>
                shown.Id + ":" + string.Join(",", Enumerable.Range(0, shown.Cards).Select(at => after.Card(index, at)!.ContentId))));
            Assert.False(after.Rows()[0].ExploreAll);
        }
        string[] all = ["cw:e1,m,x", "nu:e2", "new:s,e1"];
        Leaves(0, 0, "cw:m,x", "new:s,e1");
        Leaves(1, 0, "cw:m,x", "new:s,e1");
        Leaves(0, 1, "cw:e1,x", "nu:e2", "new:s,e1");
        // No stamp and no series, a card no progress row shows, and no card at all.
        Leaves(0, 2, all);
        Leaves(2, 0, all);
        Leaves(9, 0, all);
        Leaves(0, 9, all);
    }
}
