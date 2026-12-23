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
    [InlineData("series", false)]
    [InlineData("season", false)]
    [InlineData("episode", false)]
    [InlineData("video", false)]
    [InlineData("music", false)]
    [InlineData("books", false)]
    [InlineData("ebook", false)]
    [InlineData("unknown", false)]
    [InlineData("", false)]
    [InlineData(null, false)]
    public void AudiobooksAreTheItemsThatCannotPlay(string? type, bool audiobook)
    {
        Assert.Equal(audiobook, Playability.IsAudiobook(type));
        Assert.Equal(!audiobook, Playability.CanPlay(type));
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
