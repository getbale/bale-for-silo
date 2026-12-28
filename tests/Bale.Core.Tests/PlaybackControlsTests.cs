using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackControlsTests
{
    [Fact]
    public void AnEpisodeHasItsOwnName()
    {
        Assert.Equal("Hello, Ms. Cobel", PlaybackControlsText.Title(Detail("episode", "Severance", "Hello, Ms. Cobel")));
        Assert.Equal("Film", PlaybackControlsText.Title(Detail("movie", "Film", null)));
    }

    private static ItemDetail Detail(string type, string title, string? subtitle) =>
        new("id", type, title, subtitle, null, null, null, null, [], null, [], [], null, [], null, "id", null, null, new(false, false, false), []);
}
