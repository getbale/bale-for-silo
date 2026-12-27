using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › Playback › Episodes: Show Next Up, Skip Intros and Skip Credits (TvSettingsScreen.kt:1395, :1403, :1408). The
/// reads and writes are PlaybackSettingsFeedTests.
/// </summary>
public class SkipSettingsWiringTests
{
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
    }

    [Fact]
    public void NextEpisodeOffersOffOnlyWhereTheServerHasIt()
    {
        var picker = NextEpisodeChoices.Picker(new NextEpisodeSetting(OffersOff: true));
        Assert.Equal("Next episode", picker.Title);
        Assert.Equal(["Use profile setting", "Auto-play", "Ask", "Off"], picker.Options.Select(option => option.Label));
        Assert.Equal(picker.Options.SkipLast(1), NextEpisodeChoices.Picker(new NextEpisodeSetting()).Options);
        Assert.Equal(("profile", 0), (picker.SelectedId, picker.FocusIndex));
        foreach (var mode in NextEpisodeChoices.All)
        {
            // This Xbox's own mode is checked, and choosing it names the same mode.
            var own = NextEpisodeChoices.Picker(new NextEpisodeSetting(mode, DeviceOverride: true, OffersOff: true));
            Assert.Equal(NextEpisodeChoices.Label(mode), own.Options[own.FocusIndex].Label);
            Assert.Equal(mode, NextEpisodeChoices.FromId(own.SelectedId!));
            Assert.Equal(0, NextEpisodeChoices.Picker(new NextEpisodeSetting(mode, DeviceOverride: false, OffersOff: true)).FocusIndex);
        }
        Assert.Null(NextEpisodeChoices.FromId(SettingsChoice.UseProfileId));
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
    }
}
