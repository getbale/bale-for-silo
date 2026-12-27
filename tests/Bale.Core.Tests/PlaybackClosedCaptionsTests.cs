using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// The rows of closed captions in the player's subtitle lists (<see cref="PlaybackClosedCaptions"/>, docs/closed-captions.md):
/// one for every channel that was found (owner, 2026-11-26). What is found, what a pick does and what a remount keeps is Rust
/// (native/bale-core/src/player_subtitles/tests/captions.rs); how the player page uses it is PlayerClosedCaptionsWiringTests.
/// </summary>
public class PlaybackClosedCaptionsTests
{
    private const uint Cc1 = 1, Cc2 = 2, Cc3 = 4, Cc4 = 8;

    private static readonly PlaybackSelectorOption Off = new("Off", "No subtitles", true, TrackIndex: -1);
    private static readonly PlaybackSelectorOption English = new("English", "SRT", false, TrackIndex: 0);

    [Fact]
    public void WithoutAChannelTheListStaysTheServers()
    {
        IReadOnlyList<PlaybackSelectorOption> options = [Off, English];
        Assert.Same(options, PlaybackClosedCaptions.None.WithEntries(options));
    }

    [Fact]
    public void ALoneCc1IsTheOneCcRowAfterTheServers()
    {
        // TvSubtitleHudState.kt buildTvSubtitleHudOptions: player-discovered tracks after the server's rows; nothing picks it.
        // CC1 alone keeps Android's one "CC" row (owner, 2026-11-26).
        Assert.Equal([Off, English, new PlaybackSelectorOption("CC", string.Empty, false, TrackIndex: -2)],
            Found(Cc1).WithEntries([Off, English]));
    }

    [Fact]
    public void EveryChannelFoundGetsItsOwnRowInChannelOrder()
    {
        // Deliberate deviation (owner, 2026-11-26): Media3 shows one CC1 track; Bale lists every channel the stream carries.
        // A channel other than CC1 alone is named by its number.
        Assert.Equal([Off, Row("CC3", 3)], Found(Cc3).WithEntries([Off]));
        // CC1 is "CC1" once it is not alone.
        Assert.Equal([Off, English, Row("CC1", 1), Row("CC3", 3)], Found(Cc1 | Cc3).WithEntries([Off, English]));
        Assert.Equal([Off, Row("CC1", 1), Row("CC2", 2), Row("CC3", 3), Row("CC4", 4)], Found(Cc1 | Cc2 | Cc3 | Cc4).WithEntries([Off]));
    }

    [Fact]
    public void EachChannelHasItsOwnTrackIndexThatNoServerTrackUses()
    {
        // -1 is Off and 0 and up are the server's combined subtitle indexes: the CC rows take -2 to -5.
        Assert.Equal([-2, -3, -4, -5], new uint[] { 1, 2, 3, 4 }.Select(PlaybackClosedCaptions.TrackIndexOf));
        foreach (var index in new[] { -2, -3, -4, -5 }) Assert.True(PlaybackClosedCaptions.IsRow(index));
        foreach (var index in new[] { -6, -1, 0, 1, 2, int.MinValue, int.MaxValue }) Assert.False(PlaybackClosedCaptions.IsRow(index));
        Assert.Throws<ArgumentOutOfRangeException>(() => PlaybackClosedCaptions.TrackIndexOf(0));
        Assert.Throws<ArgumentOutOfRangeException>(() => PlaybackClosedCaptions.TrackIndexOf(5));
    }

    [Fact]
    public void WhileCaptionsAreOnTheirRowIsTheOnlyCheckedOne()
    {
        Assert.Equal([Off with { IsSelected = false }, English, new("CC", string.Empty, true, TrackIndex: -2)],
            (Found(Cc1) with { Selected = true }).WithEntries([Off, English]));
        // CC3 was found later: the checked row keeps its track index and is named CC1 now.
        Assert.Equal([Off with { IsSelected = false }, Row("CC1", 1, selected: true), Row("CC3", 3)],
            (Found(Cc1 | Cc3) with { Selected = true }).WithEntries([Off]));
        Assert.Equal(["CC3"], Checked(new(3, Cc1 | Cc3, true), Off, English));
        // Off keeps the channel that was picked last, and checks nothing.
        Assert.Equal(["Off"], Checked(new(3, Cc1 | Cc3, false), Off, English));
        // A server's subtitle plays.
        Assert.Equal(["English"], Checked(Found(Cc1), Off with { IsSelected = false }, English with { IsSelected = true }));
        // A picked channel has its row even if it wasn't found.
        Assert.Equal(["CC2"], Checked(new(2, 0, true), Off));
    }

    [Fact]
    public void TheCcRowsAreTracksOfTheOptionsPanelWithoutAttributes()
    {
        var rows = PlaybackOptionsTabs.TrackRows(Found(Cc1).WithEntries([Off]));
        Assert.Equal([new PlaybackTrackRow("Off", null, true, -1), new PlaybackTrackRow("CC", null, false, -2)], rows);
        // TvPlayerHud.kt "Tracks · N" counts every row but Off, and a file with only captions still shows the Subtitles tab.
        Assert.Equal(1, PlaybackOptionsTabs.TrackCount(rows));
        Assert.Contains(PlaybackOptionsTab.Subtitles, PlaybackOptionsTabs.Visible(false, 1, PlaybackOptionsTabs.TrackCount(rows), 0));

        // Each channel is a track of its own.
        rows = PlaybackOptionsTabs.TrackRows(Found(Cc1 | Cc2 | Cc4).WithEntries([Off, English]));
        Assert.Equal(["Off", "English", "CC1", "CC2", "CC4"], rows.Select(row => row.Name));
        Assert.Equal([-1, 0, -2, -3, -5], rows.Select(row => row.TrackIndex));
        Assert.All(rows.Where(row => row.TrackIndex < -1), row => Assert.Null(row.Attributes));
        Assert.Equal(4, PlaybackOptionsTabs.TrackCount(rows));
    }

    /// <summary>The route names the codecs as the decoder of captions knows them (playback_closed_captions.rs <c>taps</c>).</summary>
    [Theory]
    [InlineData("avc", "h264")]
    [InlineData("h265", "hevc")]
    public void TheRouteNamesTheCodecsThatCaptionsAreReadFrom(string planned, string expected) =>
        Assert.Equal(expected, PlaybackRoutePolicy.Decide(PlaybackRoutePolicyTests.Plan("original_http", planned, "aac"), false).VideoCodec);

    private static PlaybackClosedCaptions Found(uint channels) => PlaybackClosedCaptions.None with { Found = channels };

    private static IEnumerable<string> Checked(PlaybackClosedCaptions captions, params PlaybackSelectorOption[] options) =>
        captions.WithEntries(options).Where(option => option.IsSelected).Select(option => option.Title);

    /// <summary>The CC row of <paramref name="channel"/> as the lists show it.</summary>
    private static PlaybackSelectorOption Row(string title, uint channel, bool selected = false) =>
        new(title, string.Empty, selected, TrackIndex: PlaybackClosedCaptions.TrackIndexOf(channel));
}
