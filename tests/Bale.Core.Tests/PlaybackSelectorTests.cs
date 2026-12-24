using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>TvAnchoredSelectorMenuStateTest.kt. What a selector offers is native/bale-core/src/formatting/options.rs.</summary>
public class PlaybackSelectorTests
{
    [Fact]
    public void MenuFocusStartsOnCheckedRowStopsAtEdgesAndRevealsBelowFoldRows()
    {
        PlaybackSelectorOption[] options = [new("Auto", "", false), new("Off", "", true)];
        Assert.Equal(1, PlaybackSelectorNavigation.InitialIndex(options));
        Assert.Equal(-1, PlaybackSelectorNavigation.InitialIndex([]));
        Assert.Null(PlaybackSelectorNavigation.NextIndex(2, 0, false));
        Assert.Null(PlaybackSelectorNavigation.NextIndex(2, 1, true));
        Assert.Equal(1, PlaybackSelectorNavigation.NextIndex(2, 0, true));
        Assert.Equal(190, PlaybackSelectorNavigation.ScrollTarget(0, 400, 60, 270, 500));
        Assert.Equal(80, PlaybackSelectorNavigation.ScrollTarget(190, 80, 60, 270, 500));
        Assert.Equal(80, PlaybackSelectorNavigation.ScrollTarget(80, 100, 60, 270, 500));
    }
}
