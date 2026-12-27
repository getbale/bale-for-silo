namespace Bale.Core.Tests;

/// <summary>
/// The subtitle appearance on its way from the settings to the player's subtitles in Rust. The page runs on the console only, so
/// it is pinned by source here; the mapping itself is SubtitleAppearanceTests, what is loaded with it
/// native/bale-core/src/player_subtitles/tests/texts.rs, and bale_gpu's side native/bale-native/src/gpu_layer_tests.rs.
/// </summary>
public class SubtitleTextStyleWiringTests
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

    /// <summary>A mount and a change get the look known then; what the server says of it follows when it has answered.</summary>
    [Fact]
    public void ThePageGivesItsSubtitlesTheAppearance()
    {
        var subtitles = Read("PlayerPage.Subtitles.cs.txt");
        InOrder(Section(subtitles, "private SubtitleStarted GiveSubtitle(", "private void AskForAnotherSubtitle("),
            "SubtitleStyle(attempt.Client)", "attempt.SubtitleAppearanceRead.IsCompleted");
        Assert.Contains("SubtitleTextStyle.For(settings.EffectiveAppearance(settings.MatchDevice ? SystemCaptions.Read() : null))", subtitles);
        Assert.Contains("attempt.SubtitleAppearanceRead = ReadSubtitleAppearanceAsync(attempt);", Read("PlayerPage.cs.txt"));
        InOrder(Section(subtitles, "private async Task ReadSubtitleAppearanceAsync(", "private void DisposeSubtitles("),
            "await attempt.Client.SubtitleSettings.RefreshAsync();",
            "if (ReferenceEquals(_attempt, attempt)) _subtitles.SetStyle(SubtitleStyle(attempt.Client), SubtitleNow());");
    }

    /// <summary>
    /// PL-9: the overlay itself raises what the controls cover. Moving the whole layer would take a line at the top of
    /// the picture out of it. How far, and that a new overlay knows, is player_subtitles/tests/overlay.rs.
    /// </summary>
    [Fact]
    public void TheOverlayRaisesWhatTheControlsCover()
    {
        var controls = Read("PlayerPage.Controls.cs.txt");
        InOrder(Section(controls, "private void UpdateSubtitleLift()", "/// <summary>OnTick: times and bar"),
            "var covered = _controls.Visible && !OptionsOpen && !UpNextVisible;",
            "_subtitles.SetCovered(covered, _startMotion.AnimationsEnabled ? 160u : 0);");
        Assert.DoesNotContain("SubtitleLayer.Translation", controls);
    }
}
