using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>
/// Android TV db87f835f: CollectionRowTest.kt and TvCollectionMarqueeTest.kt, for the collection cards C# still makes (a
/// title's Collections). The rows of Home and of a library are <see cref="LandingFeedTests"/>'s.
/// </summary>
public class CollectionRowTests
{
    private static readonly CollectionOwners Owners = new("me", new Dictionary<string, string> { ["other"] = "Alex", ["blank"] = " " });

    [Fact]
    public void OwnerNameOnlyForAnotherProfilesPersonalCollection()
    {
        Assert.Equal("Alex", Owners.OwnerName(new("1", true, null, "other")));
        Assert.Null(Owners.OwnerName(new("1", true, null, "me")));
        Assert.Null(Owners.OwnerName(new("1", false, "4", "other")));
        Assert.Null(Owners.OwnerName(new("1", true, null, "blank")));
        Assert.Null(Owners.OwnerName(new("1", true, null, "missing")));
        Assert.Null(new CollectionOwners(null, Owners.NamesById).OwnerName(new("1", true, null, "other")));
    }

    [Theory]
    [InlineData("me", 0L, true, "0 items")]
    [InlineData("me", 1L, true, "1 item")]
    [InlineData("me", 3L, true, "3 items")]
    [InlineData("missing", 1200L, true, "1,200 items")]
    [InlineData("other", 1200L, true, "by Alex")]
    [InlineData("other", 1200L, false, "by Alex")]
    [InlineData("me", 3L, false, null)]
    [InlineData("me", null, true, "0 items")]
    public void ACaptionNamesTheMakerElseTheCount(string creator, long? count, bool showCounts, string? caption) =>
        Assert.Equal(caption, CollectionRows.Caption(new("1", true, null, creator), count, showCounts, Owners));

    [Fact]
    public void ACollectionCardOpensItsCollectionAndItsHeroFallsBackToThePoster()
    {
        static Uri? Resolve(string? url) => url is null ? null : new Uri("https://silo.example.com" + url);
        var card = CollectionRows.ToCard(new SectionCollectionCard
        {
            Id = "10", Source = SectionCollectionCard_source.Library, LibraryId = "1", Title = "Heists", ItemCount = 3,
            PosterUrl = "/p/10.jpg", BackdropUrl = "/b/10.jpg",
        }, Resolve, showCounts: true, Owners);
        Assert.Equal(("collection:library:10", "Heists", "3 items"), (card.ContentId, card.Title, card.Subtitle));
        Assert.Equal(new CollectionTarget("10", false, "1", null), card.Collection);
        Assert.Equal("https://silo.example.com/b/10.jpg", card.BackdropUrl!.ToString());

        // Without a backdrop the hero uses the poster (tvMarqueeItem).
        var shared = CollectionRows.ToCard(new SectionCollectionCard
        {
            Id = "10", Source = SectionCollectionCard_source.User, CreatorProfileId = "other", PosterUrl = "/p/12.jpg",
        }, Resolve, showCounts: true, Owners);
        Assert.Equal(("collection:user:10", "by Alex", true), (shared.ContentId, shared.Subtitle, shared.Collection!.UserCollection));
        Assert.NotNull(shared.ImageUrl);
        Assert.Equal(shared.ImageUrl, shared.BackdropUrl);
    }
}
