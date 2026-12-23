using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>
/// Android TV db87f835f: CollectionRowTest.kt, for who made a collection. The rows of Home and of a library are
/// <see cref="LandingFeedTests"/>'s, a title's <see cref="TitleFeedTests"/>'.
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
}
