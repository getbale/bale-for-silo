using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// A track picked in the player saved as the series' or movie's track preference once a plan plays it
/// (TvPlayerViewModel.kt rememberSeriesAudioChoice / rememberSeriesSubtitleChoice / sendCommittedSeriesWrites; silo-roku
/// 3ae62aa trackPrefs.spec.bs): what each pick saves, for which item, and when.
/// </summary>
public class PlayerTrackPreferencesTests
{
    private const string FileId = "42";

    /// <summary>What saves which pick, and when: native/bale-core/src/player_session/tests/track_picks.rs and
    /// track_preferences/tests/played_tracks.rs. This is the way there and back.</summary>
    [Fact]
    public async Task APickOfAPlayIsTakenOnceAPlanPlaysIt()
    {
        using var server = new LoopbackApiServer(_ => (204, ""));
        using var client = GridFeedTests.SignedIn(server);
        var play = client.Playback.Assume("session", Start(), Plan(audio: 1), new PlaybackTestSupport.Installation());
        Assert.Empty(play.TakePlayedTracks(Episode()));

        var waits = play.PickTrack(PlayerTrackKind.Audio, 0);
        Assert.False(waits.IsPlaying);
        Assert.Empty(play.TakePlayedTracks(Episode()));
        play.RefuseTrack(waits);

        Assert.True(play.PickTrack(PlayerTrackKind.Audio, 1).IsPlaying);
        Assert.True(play.PickTrack(PlayerTrackKind.Subtitle, -1).IsPlaying);
        var played = play.TakePlayedTracks(Episode());
        Assert.Equal(new[] { PlayerTrackKind.Audio, PlayerTrackKind.Subtitle }, played.Select(track => track.Kind));
        Assert.All(played, track => Assert.Equal("show", track.Write!.OwnerId));
        Assert.Equal(1, played[0].Write!.Body.GetProperty("audio_track_index").GetInt32());
        Assert.Equal("off", played[1].Write!.Body.GetProperty("subtitle_mode").GetString());
        Assert.Empty(play.TakePlayedTracks(Episode()));

        // A series' extra names its series, but a pick in its player is saved for neither (silo-server buildExtraItemDetail).
        play.PickTrack(PlayerTrackKind.Audio, 1);
        Assert.Null(Assert.Single(play.TakePlayedTracks(Titled("extra-1", "extra", "show"))).Write);
    }

    [Fact]
    public void TheReturnToDetailGathersOneItemsSavedKinds()
    {
        var audio = TrackWrite("show", SecondAudio());
        var subtitle = TrackWrite("show", SubtitleOff());
        var first = PlayerTrackChoiceReturn.With(null, audio);
        Assert.Equal(new PlayerTrackChoiceReturn("show", Audio: true, Subtitle: false), first);
        // Up Next keeps the series: the kinds add up.
        Assert.Equal(new PlayerTrackChoiceReturn("show", true, true), PlayerTrackChoiceReturn.With(first, subtitle));
        // Another item starts over.
        Assert.Equal(new PlayerTrackChoiceReturn("movie", false, true),
            PlayerTrackChoiceReturn.With(first, subtitle with { OwnerId = "movie" }));
    }

    [Fact]
    public async Task APlayerWriteIsTheDetailPutAndReadsCanWaitForIt()
    {
        var arrived = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var release = new ManualResetEventSlim();
        using var server = new LoopbackApiServer(_ =>
        {
            arrived.TrySetResult();
            release.Wait();
            return (204, "");
        });
        using var client = GridFeedTests.SignedIn(server);
        var feed = client.Detail;
        // Nothing on its way: no wait.
        await feed.WhenTrackChoicesSavedAsync().WaitAsync(DetailFeedChangesTests.Settle / 2);

        var audio = TrackWrite("show", SecondAudio());
        var write = feed.SaveTrackPreferenceAsync(audio);
        await arrived.Task.WaitAsync(TimeSpan.FromSeconds(5));
        // A read after the pick waits for the write in flight (tvOS settlePendingWrites), but not for long.
        var settled = feed.WhenTrackChoicesSavedAsync();
        await Task.Delay(50);
        Assert.False(settled.IsCompleted);
        release.Set();
        await write.WaitAsync(TimeSpan.FromSeconds(5));
        await settled.WaitAsync(TimeSpan.FromSeconds(5));

        await feed.SaveTrackPreferenceAsync(TrackWrite("show", SubtitleOff()));
        Assert.Equal(new[] { "PUT /api/v2/audio-prefs/show", "PUT /api/v2/subtitle-prefs/show" },
            server.Requests.Select(request => $"{request.Method} {request.Target}"));
        using var audioBody = JsonDocument.Parse(server.Requests[0].Body);
        Assert.Equal(1, audioBody.RootElement.GetProperty("audio_track_index").GetInt32());
        Assert.Equal("jpn", audioBody.RootElement.GetProperty("audio_language").GetString());
        using var offBody = JsonDocument.Parse(server.Requests[1].Body);
        Assert.Equal("off", offBody.RootElement.GetProperty("subtitle_mode").GetString());
        Assert.Equal(-1, offBody.RootElement.GetProperty("subtitle_track_index").GetInt32());
        Assert.False(offBody.RootElement.TryGetProperty("show_forced_subtitles", out _));
    }

    private static AudioPreferenceUpdate SecondAudio() => new() { AudioTrackIndex = 1, AudioLanguage = "jpn" };

    private static SubtitlePreferenceUpdate SubtitleOff() =>
        new() { SubtitleLanguage = string.Empty, SubtitleTrackIndex = -1, SubtitleMode = "off" };

    private static ItemDetail Episode() => Titled("episode-3", "episode", "show");

    private static ItemDetail Titled(string id, string type, string series) => Title(new()
    {
        ContentId = id, Type = type, Title = "Title", SeriesId = series,
        Versions = [new() { FileId = FileId, AudioTracks = [new() { Language = "eng" }, new() { Language = "jpn" }] }],
    });

    private static PlaybackStartRequestV3 Start() => PlaybackStartBuilder.Build(FileId, "profile", "attempt-id", 0,
        PlaybackSelection.Auto, ConsoleEvidence.Default, PlaybackTestSupport.Identity);

    private static PlaybackPlan Plan(int audio) => new()
    {
        Stream = new() { Url = "/stream" },
        Source = new PlaybackSource { MediaFileId = FileId },
        SelectedTracks = new SelectedTracks { Audio = new TrackIdentity { Id = $"file:{FileId}:audio:{audio}", Index = audio } },
    };
}
