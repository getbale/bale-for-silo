using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// The subtitle settings where they count. The Xbox app compiles only on Windows, so the Auto callers and the dialog are
/// pinned by source here; the page is native/bale-app's, the reads, writes and mappings are SubtitleSettingsFeedTests and SubtitleAppearanceTests, the renderer's side SubtitleTextStyleWiringTests.
/// </summary>
public class SubtitleSettingsWiringTests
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
    public void AQuestionsDestructiveButtonIsDrawnRed()
    {
        var dialog = Read("SkylineModalDialog.cs.txt");
        // Cancel, the secondary and the destructive button, in that order; the destructive one is drawn red by Rust.
        Assert.Contains("var slots = new List<Slot>(3) { new(SkylineModalDialogAction.Primary, primaryLabel) };", dialog);
        Assert.Contains("slot.Action == SkylineModalDialogAction.Destructive", dialog);
        Assert.Contains("host.Focus(FocusState.Programmatic)", dialog);
    }

    [Fact]
    public void DetailAndUpNextStartAutoFromTheSubtitleSettings()
    {
        var policy = Read("xbox-src/Services/AutoTrackPolicy.cs");
        InOrder(policy, "client.SubtitleSettings.ReadPreferencesAsync(cancellation)", "client.GetProfilesAsync(cancellation)",
            "SubtitlePreferences.AutoContextFor(await preferences, profile)");
        Assert.DoesNotContain("new(profile.SubtitleLanguage", policy);
        InOrder(Read("xbox-src/RustDetailPage.View.cs"), "auto = await AutoTrackPolicy.ReadAsync(client, Failed, token);", "page.GoBy(auto);");
        InOrder(Section(Read("PlayerPage.UpNext.cs.txt"), "private static async Task<PlaybackSelection> NextEpisodeSelectionAsync(",
            "private async Task AdvanceToNextAsync("), "await AutoTrackPolicy.ReadAsync(attempt.Client,", "detail.Files.Launch(auto)");
        InOrder(Read("xbox-src/Services/CardPlayback.cs"), "await AutoTrackPolicy.ReadAsync(client,", "detail.Files.Launch(auto)");
    }

    [Fact]
    public void TheConsoleCaptionReaderLogsNoText()
    {
        var captions = Read("SystemCaptions.cs.txt");
        Assert.DoesNotContain("ex.Message", captions);
        Assert.DoesNotContain("#if DEBUG_SERVER", captions);
    }
}
