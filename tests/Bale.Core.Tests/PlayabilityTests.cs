using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>ui-pages B.1 "Audiobooks: coming soon" (decisions #41): audiobooks offer no Play until their playback exists.</summary>
public class PlayabilityTests
{
    [Theory]
    [InlineData("audiobook", true)]
    [InlineData("audiobooks", true)]
    [InlineData(" AudioBook ", true)]
    [InlineData("movie", false)]
    [InlineData("episode", false)]
    [InlineData("ebook", false)]
    [InlineData("", false)]
    [InlineData(null, false)]
    public void AudiobooksAreTheItemsThatCannotPlay(string? type, bool audiobook)
    {
        Assert.Equal(audiobook, Playability.IsAudiobook(type));
        Assert.Equal(!audiobook, Playability.CanPlay(type));
    }

    [Fact]
    public void TheComingSoonLabelIsTheSpecsText() => Assert.Equal("Audiobooks coming soon", Playability.ComingSoonLabel);

    [Theory]
    [InlineData(null, false, false)]
    [InlineData(1500.0, true, true)]
    public void AnAudiobooksDetailShowsOnlyTheComingSoonPillWatchlistAndMore(double? resume, bool onList, bool trailer)
    {
        var book = new ItemDetail("b", "audiobook", "Book", null, null, null, null, "Overview", [], null, [], [], "By X", [], null,
            "b", null, resume, new(onList, false, false), []) { DurationSeconds = 6000 };
        var actions = RustDetailItems.Actions(book, hasTrailer: trailer);
        Assert.Equal(["coming-soon", "watchlist", "more"], actions.Select(action => action.Kind));
        Assert.Equal("Audiobooks coming soon", actions[0].Label);
        Assert.Null(actions[0].Detail);
        Assert.Null(actions[0].Progress);
        Assert.Null(actions[0].Icon);
        Assert.Equal(onList, actions[1].On);
    }

    [Theory]
    [InlineData("audiobook")]
    [InlineData("audiobooks")]
    public void ContinueWatchingCardMenusOfferNoPlayOrResumeOnAnAudiobook(string type)
    {
        var book = new MediaCard("b", type, "Book", null, null, null, null, null, null, null, null, null, null, [], null, null, null)
            { PositionSeconds = 1200 };
        var menu = CardMenu.ForCard(book, home: true, sectionType: "continue_watching");
        Assert.DoesNotContain(menu, entry => entry.Action == CardAction.Play);
        Assert.Contains(menu, entry => entry.Action == CardAction.Watched);
        Assert.Contains(menu, entry => entry.Action == CardAction.Favorite);
        var movie = book with { Type = "movie" };
        Assert.Contains(CardMenu.ForCard(movie, home: true, sectionType: "continue_watching"), entry => entry.Action == CardAction.Play);
    }
}
