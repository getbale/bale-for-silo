using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Core.Tests;

/// <summary>What the host knows of a title's page, and what it takes from the player for it.</summary>
[Collection("What the player left")]
public sealed class RustTitleEntryTests
{
    /// <summary>Behavior-spec PM-Movie-4: however long a chain of similar titles gets, it adds one page.</summary>
    [Fact]
    public void AChainOfSimilarTitlesAddsOnePage()
    {
        // An episode's page shows its series, which is the title the chain starts with then.
        var start = new RustTitleEntry("1-1") { ShownId = "show" };
        var film = new RustTitleEntry("film") { IsSimilar = true };
        Assert.Equal(SimilarTitle.OpensOnTop, start.Choose("film", below: null));
        Assert.Equal(SimilarTitle.OpensOnTop, start.Choose("film", below: film));
        Assert.Equal(SimilarTitle.TakesThePlace, film.Choose("other", below: start));
        Assert.Equal(SimilarTitle.IsBelow, film.Choose("show", below: start));
        // The page below may have no title yet, or be no title's.
        Assert.Equal(SimilarTitle.IsBelow, film.Choose("other", below: new RustTitleEntry("other")));
        Assert.Equal(SimilarTitle.TakesThePlace, film.Choose("show", below: null));
    }

    /// <summary>Whether it is about the page's own title is the page's to say (native/bale-app/src/title_page/tests/returns.rs).</summary>
    [Fact]
    public void WhicheverPageComesNextTakesWhatThePlayerLeft()
    {
        SeriesReturn.Record(new("show", "2-2", 2));
        TrackChoiceReturn.Record(TitleTestSupport.TrackWrite("show", new SubtitlePreferenceUpdate()));
        var next = new RustTitleEntry("film");
        next.TakeReturn();
        Assert.Equal(new SeriesPlaybackReturn("show", "2-2", 2), next.Played);
        Assert.Equal("show", next.SavedTracks?.OwnerId);

        var later = new RustTitleEntry("show");
        later.TakeReturn();
        Assert.Null(later.Played);
        Assert.Null(later.SavedTracks);
    }

    /// <summary>The server holds the choice made in the player, so a page that was not shown yet must still hear of it.</summary>
    [Fact]
    public void AChoiceIsKeptUntilThePageHasIt()
    {
        var entry = new RustTitleEntry("show");
        TrackChoiceReturn.Record(TitleTestSupport.TrackWrite("show", new SubtitlePreferenceUpdate()));
        entry.TakeReturn();
        entry.TakeReturn();
        Assert.NotNull(entry.SavedTracks);
        entry.GaveReturn();
        entry.TakeReturn();
        Assert.Null(entry.SavedTracks);
    }
}
