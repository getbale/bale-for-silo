using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// How the Xbox player and Detail page use <see cref="PlayerTrackPreferences"/> (TvPlayerViewModel.kt: a pick is saved
/// once its change commits; silo-roku 3ae62aa: Detail reads its choices again after such a player). The pages compile
/// only on Windows, so their wiring is pinned by source here; the decisions are PlayerTrackPreferencesTests.
/// </summary>
[Collection("What the player left")]
public class PlayerTrackPreferenceWiringTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }

    [Fact]
    public void APickWaitsForAPlanThatPlaysItAndAChangeThatEndsBeforeOneIsAdoptedDropsIt()
    {
        var tracks = Read("PlayerPage.Tracks.cs.txt");
        // The checked row comes through too: a pick of what plays is saved at once, without a replan.
        var chosen = Section(Read("PlayerPage.Options.cs.txt"), "private void ChooseShelfItem(", "private void OnOptionsKeyDown(");
        Assert.Contains("row.TrackIndex", chosen);
        Assert.Contains("OnTrackRowClick(", chosen);
        Assert.DoesNotContain("IsSelected", chosen);
        var change = Section(tracks, "private async Task ChangeTracksAsync(", "private async Task<bool?> TrySwitchAudioLocallyAsync(");
        // A busy player keeps no pick: it is staged only once the change owns the player.
        InOrder(change,
            "if (!_lifecycle.Wait(0))",
            "_trackPicks.Picked(pick);",
            "if (attempt.Plan is { } playing && PlayerTrackPreferences.Plays(pick, playing, attempt.FileId!))\n                {\n                    adopted = true;\n                    SaveTrackPicks(attempt);\n                    return;",
            "switch (await TrySwitchAudioLocallyAsync(attempt, media, audioIndex, subtitleIndex))\n            {\n                case true:\n                    adopted = true;\n                    // A Dolby reopen (ReopenOnAudioAsync) reports on the mount it opened.\n                    reportAudio = (attempt, attempt.Media ?? media, audioIndex!.Value);\n                    return;\n                case null:",
            "return;",
            "attempt.Play!.AskForTracksAsync(",
            "Log.Info(\"player: track change refused; playback continues unchanged\");\n                return;",
            "if (TryAdoptSubtitleInPlace(attempt, media, answer, audioIndex))\n            {\n                adopted = true;",
            "// Saved when the replacement opens, if the answer plays the pick (OnMediaOpened, SaveTrackPicks).\n            adopted = true;",
            "await RemountOnTracksAnswerAsync(",
            "finally\n        {\n            // A refused, failed or abandoned change never makes its pick the viewer's choice; a newer pick waits on.\n            if (pick is not null && !adopted) _trackPicks.Refused(pick);");

        // The local audio switch and the in-place subtitle answer are plans that play the pick.
        InOrder(Section(tracks, "private async Task<bool?> TrySwitchAudioLocallyAsync(", "private bool TryAdoptSubtitleInPlace("),
            "attempt.Play.SwitchedAudio(index);", "SaveTrackPicks(attempt);");
        // The report that follows a local switch adopts an answer on the same stream; any other is mounted elsewhere.
        var report = Section(tracks, "private async Task ReportLocalAudioAsync(", "private async Task RemountOnTracksAnswerAsync(");
        // Only once the player plays again and outside the pick's gate and seek flags (a declined switch looped otherwise).
        InOrder(tracks, "if (pick is not null && !adopted) _trackPicks.Refused(pick);", "_lifecycle.Release();", "EndReplanSeeks();",
            "if (reportAudio is { } report) _ = ReportLocalAudioAsync(report.Attempt, report.Media, report.Index);");
        InOrder(report, "MediaPlaybackState.Playing", "await Task.Delay(250", "if (!_lifecycle.Wait(0))", "BeginReplanSeeks();",
            "attempt.Play.ReportAudioAsync(", "if (!IsCurrent(attempt, media)) return;",
            "answer.Change is { } change", "await RemountOnAudioReportAsync(", "return;", "attempt.Play.Take(answer);",
            "catch (OperationCanceledException)");
        Assert.DoesNotContain("MountPlanAsync(", report);
        Assert.DoesNotContain("DisposeMount(", report);
        Assert.DoesNotContain("Pause(", report);
        Assert.DoesNotContain("_seeking", report);
        Assert.DoesNotContain("_remounting", report);
        InOrder(Section(tracks, "private bool TryAdoptSubtitleInPlace(", "private void SaveTrackPicks("),
            "attempt.Play!.Take(answer);", "ChangeSubtitle(attempt, media);", "SaveTrackPicks(attempt);");

        // A save never fails playback, tells the Detail page underneath, and outlives the player: no attempt token.
        var save = tracks[tracks.IndexOf("private void SaveTrackPicks(", StringComparison.Ordinal)..];
        InOrder(save, "try", "_trackPicks.Settle(attempt.Request.Detail, plan, attempt.FileId)",
            "PagesWindow.TracksSaved(write);", "_ = SaveTrackPreferenceAsync(attempt.Client.Detail, write, kind);",
            "catch (Exception ex) { LogFailure(\"track preference\", ex); }", "await feed.SaveTrackPreferenceAsync(write);");
        Assert.DoesNotContain("Cancellation", save);
    }

    [Fact]
    public void APlanThatOpensSavesThePicksItPlaysAndANewAttemptForgetsThem()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        var opened = Section(media, "private void OnMediaOpened(", "// Also the in-player audio picker's local switch");
        // A mount whose embedded subtitle cannot be drawn replans first; it never counts as playing the pick.
        InOrder(opened, "if (_subtitles.Opened(media.Number, attempt.Replanned))", "AskForAnotherSubtitle(attempt, media);", "return;",
            "media.Opened = true;\n            Log.Info(\"player: opened\");", "SaveTrackPicks(attempt);", "media.Opening.TrySetResult(true);");

        var page = Read("PlayerPage.cs.txt");
        InOrder(Section(page, "private async Task StartAttemptAsync()", "private async Task AttachSessionAsync("),
            "_trackPicks.Clear();\n            var attempt = _attempt = new Attempt(request, client);");

        // Up Next lets a pick's write land before the next episode's detail and start (the server resolves an omitted
        // audio track from the saved preference).
        InOrder(Read("PlayerPage.UpNext.cs.txt"), "await attempt.Client.Detail.WhenTrackChoicesSavedAsync();",
            "var detail = await attempt.Client.Detail.GetAsync(next.ContentId, attempt.Request.Detail.LibraryId);");

        // The film can end during those waits: then it is on its way to the next episode already, and doesn't leave.
        InOrder(Section(Read("PlayerPage.UpNext.cs.txt"), "private bool HandleEndedWithUpNext()", "private void ShowUpNextCard()"),
            "if (_advancing) return true;", "if (_nextEpisode is null) return false;");

        // The Options panel's checked row comes through as well (it was skipped before).
        Assert.Contains("if (!rows.Any(row => row.TrackIndex == trackIndex && row.IsEnabled)) return;", Read("PlayerPage.Options.cs.txt"));
    }

    /// <summary>
    /// The title's page gives up its picks of those kinds and reads the title again, which brings the choices the server now holds
    /// (native/bale-app/src/title_page/tests/returns.rs). One player can follow another before that: what each saved counts.
    /// </summary>
    [Fact]
    public void WhatOnePlayerAfterAnotherSavedAddsUp()
    {
        var saved = PlayerTrackChoiceReturn.With(null, TitleTestSupport.TrackWrite("show", new AudioPreferenceUpdate { AudioTrackIndex = 0 }));
        Assert.Equal(new PlayerTrackChoiceReturn("show", true, false), saved);
        saved = PlayerTrackChoiceReturn.With(saved, TitleTestSupport.TrackWrite("show", new SubtitlePreferenceUpdate { SubtitleTrackIndex = -1 }));
        Assert.Equal(new PlayerTrackChoiceReturn("show", true, true), saved);
        // Until a title's page has it (navigation/tests/player.rs).
        XboxSource.InOrder(XboxSource.Read("Services/PagesWindow.Player.cs"), "_savedTracks = PlayerTrackChoiceReturn.With(_savedTracks, write);",
            "Tell(WindowEvent.TracksSaved(_savedTracks));");
        Assert.Contains("if (page.IsTitle) _savedTracks = null;", XboxSource.Read("Services/PagesWindow.Asks.cs"));
    }
}
