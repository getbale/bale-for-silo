using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>Where a film opens: a resume on a keyframe near its place, anything else exactly there.</summary>
public sealed class PlaybackStartWindowTests
{
    [Fact]
    public void AResumeOpensFourToTwelveSecondsBeforeWhereTheViewerStopped()
    {
        var place = PlaybackStartPosition.ForStartRequest(null, 1500)!.Value;
        Assert.Equal(1493, place);
        Assert.Equal(new(1493, 1488, 1496), PlaybackStartWindow.Resume(place));
        Assert.Equal(new(3, 0, 6), PlaybackStartWindow.Resume(3));
        Assert.Equal(new(1493, 1493, 1493), PlaybackStartWindow.Exact(place));
    }

    [Theory]
    [InlineData(null, 1500.0, true)]
    // Not rewound: the first 30 s, and a film nobody has begun.
    [InlineData(null, 20.0, false)]
    [InlineData(null, null, false)]
    // Asked for: Start Over, and an exact place.
    [InlineData(0.0, 1500.0, false)]
    [InlineData(600.0, 1500.0, false)]
    public void OnlyARewoundResumeMayOpenBesideItsPlace(double? asked, double? saved, bool rewinds) =>
        Assert.Equal(rewinds, PlaybackStartPosition.Rewinds(asked, saved, PlaybackStartPosition.ForStartRequest(asked, saved)));

    [Fact]
    public void AMountOpensAtItsStartAndNobodySeeksThereAgain()
    {
        var media = Page("PlayerPage.Media.cs");
        Assert.Contains("Start = StartWindow(attempt, playerStart),", media);
        // Paused, nothing plays its clock to the place: it is sought there.
        Assert.True(Open(change: at => at with { Place = 90 }).Source!.OpensAtStart);
        Assert.False(Open(change: at => at with { Place = 90, Paused = true }).Source!.OpensAtStart);
        Assert.False(Open(change: at => at with { Place = 0 }).Source!.OpensAtStart);
        Assert.False(Open(change: at => at with { Place = 90, Plan = Delivered(at.Plan, "server_remux_hls"), IsHls = true }).Source!.OpensAtStart);
        Assert.Contains("if (!media.IsForwardOnly) media.OpensAtStart = source?.OpensAtStart == true;", media);
        // Where the engine begins, and the seek there: native/bale-core/src/film_order/tests/opening.rs.
        // The reader looks ahead to the end of the window: a keyframe at any place in it lies before.
        Assert.Contains("new(playerStart, StartWindow(attempt, playerStart).To) { OlderReader = OlderReader(attempt) };", Page("PlayerPage.EarlyFilm.cs"));
        Assert.Contains("attempt.ResumesAt = playerStart;", Page("PlayerPage.xaml.cs"));
    }

    private static string Page(string file) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file)).ReplaceLineEndings("\n");
}
