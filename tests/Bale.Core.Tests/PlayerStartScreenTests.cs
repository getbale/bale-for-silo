using Bale.Core.Playback;

namespace Bale.Core.Tests;

public sealed class PlayerStartScreenTests
{
    [Theory]
    [InlineData(PlaybackKeyAction.RevealControls)]
    [InlineData(PlaybackKeyAction.Select)]
    [InlineData(PlaybackKeyAction.PlayPause)]
    [InlineData(PlaybackKeyAction.OpenOptions)]
    [InlineData(PlaybackKeyAction.SkipBack)]
    [InlineData(PlaybackKeyAction.SkipForward)]
    [InlineData(PlaybackKeyAction.PreviousChapter)]
    [InlineData(PlaybackKeyAction.NextChapter)]
    public void ControlsAndTransportWaitForFirstFrame(PlaybackKeyAction action)
    {
        Assert.Equal(PlaybackKeyAction.ConsumeOnly, PlayerStartScreen.Gate(action, playbackStarted: false));
        Assert.Equal(action, PlayerStartScreen.Gate(action, playbackStarted: true));
    }

    [Theory]
    [InlineData(PlaybackKeyAction.Stop)]
    [InlineData(PlaybackKeyAction.None)]
    [InlineData(PlaybackKeyAction.ConsumeOnly)]
    public void LeavingAndNonPlayerKeysPassBeforeFirstFrame(PlaybackKeyAction action) =>
        Assert.Equal(action, PlayerStartScreen.Gate(action, playbackStarted: false));

    [Fact]
    public void FirstLogoStaysUntilReset()
    {
        var screen = new PlayerStartScreen();
        Assert.False(screen.LogoShown);
        Assert.True(screen.AcceptLogo());
        Assert.False(screen.AcceptLogo());
        Assert.True(screen.LogoShown);
        screen.Reset();
        Assert.True(screen.AcceptLogo());
    }
}
