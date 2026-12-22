using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class ArtworkIdentityTests
{
    [Fact]
    public void SignatureChangesKeepTheSamePicture()
    {
        var before = new Uri("https://example.invalid/art/revision.png?expires=1");
        var after = new Uri("https://example.invalid/art/revision.png?expires=2");
        Assert.True(ArtworkIdentity.SameSource(before, after));
        // The tint cache's key: one colour per image, however often its URL is re-signed.
        Assert.Equal("example.invalid/art/revision.png", ArtworkIdentity.Of(before));
        Assert.Equal(ArtworkIdentity.Of(before), ArtworkIdentity.Of(after));
        Assert.False(ArtworkIdentity.SameSource(before, new Uri("https://example.invalid/art/new-revision.png?expires=2")));
        Assert.False(ArtworkIdentity.SameSource(before, new Uri("https://other.invalid/art/revision.png?expires=2")));
        Assert.False(ArtworkIdentity.SameSource(before, null));
        Assert.True(ArtworkIdentity.SameSource(null, null));
        // A relative URI never throws from the comparison a card update makes.
        Assert.False(ArtworkIdentity.SameSource(before, new Uri("art/revision.png?expires=2", UriKind.Relative)));
        Assert.True(ArtworkIdentity.SameSource(new Uri("a.png?x=1", UriKind.Relative), new Uri("a.png?x=1", UriKind.Relative)));
    }

    [Fact]
    public void GeneratedAvatarQueriesStillSelectDifferentImages()
    {
        var first = new Uri("https://api.dicebear.com/9.x/bottts/png?seed=one");
        var second = new Uri("https://api.dicebear.com/9.x/bottts/png?seed=two");
        Assert.False(ArtworkIdentity.SameSource(first, second));
        Assert.NotEqual(ArtworkIdentity.Of(first), ArtworkIdentity.Of(second));
    }
}
