using Bale.Core.Playback;

namespace Bale.Core.Tests;

public sealed class PlaybackDolbyUniformTypeTests
{
    [Fact]
    public void OnlyFilesWithOneAc3FormatKeepAc3()
    {
        Assert.Equal(PlaybackDolbyUniformType.Own, PlaybackDolbyUniformType.For([("ac3", 6)]));
        Assert.Equal(PlaybackDolbyUniformType.Own, PlaybackDolbyUniformType.For([("AC3", 6), ("truehd", 8), ("ac3", 6)]));
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For([("ac3", 6), ("ac3", 2)]));
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For([("ac3", 6), ("eac3", 6)]));
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For([("eac3", 6)]));
    }

    [Fact]
    public void AnIncompleteCatalogKeepsTheUniformType()
    {
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For(null));
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For([]));
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For([("ac3", null)]));
        Assert.Equal(PlaybackDolbyUniformType.Eac3, PlaybackDolbyUniformType.For([("ac3", 6), (null, 6)]));
    }
}
