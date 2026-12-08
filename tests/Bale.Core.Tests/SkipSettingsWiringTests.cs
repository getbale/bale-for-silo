using System.Xml.Linq;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › Playback › Episodes: Show Next Up, Skip Intros and Skip Credits (TvSettingsScreen.kt:1395, :1403, :1408). The
/// page compiles only on Windows, so its layout and wiring are pinned by source here; the reads and writes are
/// PlaybackSettingsFeedTests.
/// </summary>
public class SkipSettingsWiringTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";

    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static XElement Named(XDocument document, string name) =>
        document.Descendants().Single(element => element.Attribute(Xaml + "Name")?.Value == name);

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
    public void SettingsOffersSkipIntrosAndSkipCreditsInTheEpisodesGroup()
    {
        // TvSettingsScreen.kt PlaybackPicker.IntroSkipMode on the shared sheet: "Use profile setting" leads, then the three modes,
        // the first checked while this Xbox has no value of its own (profileLayered), else this Xbox's mode.
        var picker = IntroSkipModes.Picker(new IntroSkipSetting());
        Assert.Equal(IntroSkipModes.Title, picker.Title);
        Assert.Equal(["profile", "never", "ask", "always"], picker.Options.Select(option => option.Id));
        Assert.Equal(["Use profile setting", "Never", "Ask to skip", "Skip automatically"], picker.Options.Select(option => option.Label));
        Assert.Equal(("profile", 0), (picker.SelectedId, picker.FocusIndex));
        Assert.Equal("always", IntroSkipModes.Picker(new IntroSkipSetting(IntroSkipMode.Always, DeviceOverride: true)).SelectedId);
        Assert.Equal(2, IntroSkipModes.Picker(new IntroSkipSetting(IntroSkipMode.Ask, DeviceOverride: true)).FocusIndex);

        var code = Read("SettingsPage.cs.txt");
        var rows = Read("SettingsRowsV2.txt");
        InOrder(rows, "AddHeaderV2(playback, SettingsTextV2.Episodes);",
            "AddBooleanPicker(SettingsTextV2.AutoPlay, AutoPlayButton,",
            "AddValueRow(playback, SettingsTextV2.NextUp, NextUpButton,",
            "AddValueRow(playback, SettingsTextV2.SkipIntros, IntroSkipButton,",
            "AddBooleanPicker(SettingsTextV2.SkipCredits, SkipCreditsButton,",
            "client.Settings.UseProfileAutoSkipCreditsAsync()");
        Assert.Contains("ShowPicker(SettingsSheet.IntroSkip, IntroSkipButton, IntroSkipModes.Picker(_client?.Settings.IntroSkip ?? new IntroSkipSetting()));",
            Section(code, "private void OnIntroSkipClick(", "private Task ChangeIntroSkipAsync("));
        InOrder(Section(code, "private async void OnPickerChosen(", "public bool OnBack()"), "ClosePicker();",
            "case SettingsSheet.IntroSkip when client is not null: await ChangeIntroSkipAsync(client, id);");
        InOrder(Section(code, "private Task ChangeIntroSkipAsync(", "private async Task ChangeEpisodeSettingAsync("),
            "id == SettingsChoice.UseProfileId", "client.Settings.UseProfileIntroSkipModeAsync()", "client.Settings.SetIntroSkipModeAsync(mode)");
    }

    [Fact]
    public void ShowNextUpIsAProfileLayeredPickerOfTheTvChoices()
    {
        // TvSettingsScreen.kt PlaybackPicker.NextUpPrompt on the shared sheet: "Use profile setting" leads, then
        // NextUpPromptOptions, each labelled as the row's value is.
        var picker = NextUpPromptChoices.Picker(new IntegerSetting(NextUpPromptChoices.Default));
        var tags = picker.Options.Select(option => option.Id).ToList();
        Assert.Equal(["profile", "0", "10", "30", "60", "120"], tags);
        Assert.Equal([NextUpPromptChoices.UseProfileId, .. NextUpPromptChoices.Seconds.Select(NextUpPromptChoices.Id)], tags);
        Assert.Equal([ConnectionSettings.UseProfileSetting, .. NextUpPromptChoices.Seconds.Select(NextUpPromptChoices.Label)],
            picker.Options.Select(option => option.Label));
        Assert.Equal(NextUpPromptChoices.Title, picker.Title);
        // Checked: "Use profile setting" without a value of this Xbox's own, else its lead; a lead that is no choice checks
        // none, and focus starts on the first row.
        Assert.Equal(("profile", 0), (picker.SelectedId, picker.FocusIndex));
        var minute = NextUpPromptChoices.Picker(new IntegerSetting(60, DeviceOverride: true));
        Assert.Equal(("60", 4), (minute.SelectedId, minute.FocusIndex));
        var slider = NextUpPromptChoices.Picker(new IntegerSetting(45, DeviceOverride: true));
        Assert.Equal(((string?)null, 0), (slider.SelectedId, slider.FocusIndex));
        Assert.Contains("AddValueRow(playback, SettingsTextV2.NextUp, NextUpButton, OnNextUpClick);", Read("SettingsRowsV2.txt"));

        var code = Read("SettingsPage.cs.txt");
        Assert.Contains("NextUpPromptChoices.Picker(_client?.Settings.NextUpPromptSeconds ?? new IntegerSetting(NextUpPromptChoices.Default))",
            Section(code, "private void OnNextUpClick(", "private Task ChangeNextUpAsync("));
        InOrder(Section(code, "private async void OnPickerChosen(", "public bool OnBack()"), "ClosePicker();",
            "case SettingsSheet.NextUp when client is not null: await ChangeNextUpAsync(client, id);");
        InOrder(Section(code, "private Task ChangeNextUpAsync(", "private void OnIntroSkipClick("),
            "id == NextUpPromptChoices.UseProfileId", "client.Settings.UseProfileNextUpPromptSecondsAsync()", "client.Settings.SetNextUpPromptSecondsAsync(seconds)");
    }
}
