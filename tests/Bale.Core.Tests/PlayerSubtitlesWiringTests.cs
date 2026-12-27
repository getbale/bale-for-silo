namespace Bale.Core.Tests;

/// <summary>
/// When the player page tells its subtitles in Rust what (PlayerPage.Subtitles.cs). The page runs on the console only, so the
/// order is pinned by source; what the subtitles do is native/bale-core/src/player_subtitles/tests.
/// </summary>
public class PlayerSubtitlesWiringTests
{
    private static string Method(string file, string from, string to)
    {
        var text = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file)).ReplaceLineEndings("\n");
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = 0;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at, StringComparison.Ordinal);
            Assert.True(next >= 0, "out of order or missing: " + part);
            at = next + part.Length;
        }
    }

    /// <summary>The old mount's subtitle goes, and the new one's is known before the source that hands over its pictures.</summary>
    [Fact]
    public void AMountGetsItsSubtitleBeforeItsSource()
    {
        InOrder(Method("PlayerPage.Media.cs", "private async Task MountPlanAsync(", "private async Task OpenMountAsync("),
            "_subtitles.Clear();", "try { await OpenMountAsync(attempt, media, transport, playerStart, paused, rangeRefused); }");
        InOrder(Method("PlayerPage.Media.cs", "private async Task OpenMountAsync(", "private async Task<bool> MountEngineAsync("),
            "StartSubtitles(attempt, media);", "FfmpegSource.ApplySubtitleSink(config, media.SubtitleStreamIndex, media.SubtitleSinkToken);",
            "await FFmpegMediaSource.CreateFromInputStreamAsync(forward, config).AsTask()");
    }

    /// <summary>
    /// silo-apple AetherPlaybackController.validateEmbeddedSubtitleSelection: the bound stream must be one that the source
    /// opened, and a film whose own track can't be drawn asks for another plan before it plays.
    /// </summary>
    [Fact]
    public void TheStreamsAreToldBeforeTheFilmPlays()
    {
        InOrder(Method("PlayerPage.Media.cs", "private void OnMediaOpened(", "media.Opened = true;"),
            "_subtitles.FoundStreams(media.Number, ffmpeg.SubtitleStreams.Select(stream => stream.StreamIndex).ToArray());",
            "if (_subtitles.Opened(media.Number, attempt.Replanned))", "AskForAnotherSubtitle(attempt, media);", "return;");
        InOrder(Method("PlayerPage.Subtitles.cs", "private void ChangeSubtitle(", "private SubtitleStarted GiveSubtitle("),
            "GiveSubtitle(attempt, media, isChange: true).NeedsNewPlan", "AskForAnotherSubtitle(attempt, media);");
        Assert.Contains("isDecoder: false, isNetwork: false, PlaybackEmbeddedSubtitleFailure.Failure);",
            Method("PlayerPage.Subtitles.cs", "private void AskForAnotherSubtitle(", "private static SubtitleTextStyle"));
    }

    /// <summary>A source that is open can't be told of another stream in it: that answer is mounted anew.</summary>
    [Fact]
    public void AnAnswerThatTheOpenSourceCantDrawIsNotTakenInPlace() =>
        InOrder(Method("PlayerPage.Tracks.cs", "private bool TryAdoptSubtitleInPlace(", "private void SaveTrackPicks("),
            "if (answer.SubtitleOpensSource) return false;", "attempt.Play!.Take(answer);", "ChangeSubtitle(attempt, media);");

    /// <summary>The clock is that of the film, not of the source, and a seek in flight isn't told as a place.</summary>
    [Fact]
    public void TheClockIsTheFilms()
    {
        InOrder(Method("PlayerPage.Subtitles.cs", "private SubtitleMoment SubtitleNow()", "private void PushSubtitleClock("),
            "Mount = isCurrent ? media!.Number : 0,", "Position = player is null ? _sourcePosition : SourcePosition(_attempt!),",
            "IsSeeking = _seeking ? 1u : 0u,");
        var seek = Method("PlayerPage.Seek.cs", "private async Task<SeekResult> SeekAsync(", "private async Task<Mount?> ReanchorSeekAsync(");
        Assert.Contains("PushSubtitleClock(force: true);", seek);
    }

    [Fact]
    public void ThePagesEndClosesThem() =>
        Assert.Contains("Cleanup(\"close subtitles\", _subtitles.Dispose);",
            Method("PlayerPage.xaml.cs", "private async Task ShutdownCoreAsync(", "SetDisplayActive(false);"));
}
