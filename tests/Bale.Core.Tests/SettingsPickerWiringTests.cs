using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// Every Settings picker is the one shared sheet, Controls/SettingsPickerSheet (TVSettingsPickerSheet,
/// TVSettingsComponents.swift:663-884; TvSettingsPickerSheet), its rows from a Bale.Core SettingsPickerModel.
/// </summary>
public class SettingsPickerWiringTests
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
    public void UseProfileSettingLeadsTheProfileLayeredPickers()
    {
        // TVSettingsComponents.swift:21-26 TVSettingsOptions.useProfileSetting; TvSettingsScreen.kt UseProfileSettingId.
        Assert.Equal(new SettingsChoice("profile", "Use profile setting"), SettingsChoice.UseProfile);
        Assert.Equal(SettingsChoice.UseProfileId, NextUpPromptChoices.UseProfileId);
        foreach (var picker in new[]
        {
            BufferingQualityModes.Picker(new BufferingQualitySetting()), NextUpPromptChoices.Picker(new IntegerSetting(30)),
            IntroSkipModes.Picker(new IntroSkipSetting()),
        })
        {
            Assert.Equal(SettingsChoice.UseProfile, picker.Options[0]);
            // Without a value of this Xbox's own the lead is checked, and focus opens on it.
            Assert.Equal(SettingsChoice.UseProfileId, picker.SelectedId);
            Assert.Equal(0, picker.FocusIndex);
        }
    }

    [Theory]
    [InlineData(BufferingQualityMode.Never, "never", 1)]
    [InlineData(BufferingQualityMode.Ask, "ask", 2)]
    [InlineData(BufferingQualityMode.Always, "always", 3)]
    public void BufferingQualityChecksThisXboxsMode(BufferingQualityMode mode, string id, int focus)
    {
        // TvSettingsScreen.kt PlaybackPicker.BufferingQualityMode: "Use profile setting", then the modes in manifest order.
        var picker = BufferingQualityModes.Picker(new BufferingQualitySetting(mode, DeviceOverride: true, Supported: true));
        Assert.Equal(BufferingQualityModes.Title, picker.Title);
        Assert.Equal(["profile", "never", "ask", "always"], picker.Options.Select(option => option.Id));
        Assert.Equal(["Use profile setting", "Never", "Ask first", "Automatically"], picker.Options.Select(option => option.Label));
        Assert.Equal((id, focus), (picker.SelectedId, picker.FocusIndex));
        Assert.All(picker.Options.Skip(1), option => Assert.Equal(option.Id, BufferingQualityModes.Wire(BufferingQualityModes.FromWire(option.Id)!.Value)));
    }

    [Theory]
    [InlineData(true, "automatic", 0)]
    [InlineData(false, "askEveryLaunch", 1)]
    public void ProfileLaunchExplainsEachChoice(bool automatic, string id, int focus)
    {
        // TVGeneralSettingsView.swift:40-49 and TVSettingsComponents.swift:33-36: each choice with its tvDescription.
        var picker = ProfileLaunch.Picker(automatic);
        Assert.Equal("Profile Selection", picker.Title);
        Assert.Equal(["automatic", "askEveryLaunch"], picker.Options.Select(option => option.Id));
        Assert.Equal(["Automatic", "Every Time"], picker.Options.Select(option => option.Label));
        Assert.Equal([ProfileLaunch.Description(true), ProfileLaunch.Description(false)], picker.Options.Select(option => option.Detail));
        Assert.Equal("Use the last selected profile when Bale launches. A protected profile can reopen without its PIN.", ProfileLaunch.Description(true));
        Assert.Equal("Show Who's Watching each time Bale launches.", ProfileLaunch.Description(false));
        Assert.Equal((id, focus), (picker.SelectedId, picker.FocusIndex));
        Assert.Equal(automatic, ProfileLaunch.FromId(id));
        Assert.Null(ProfileLaunch.FromId("afterOneHour"));
        Assert.Null(ProfileLaunch.FromId(null));
    }

    [Fact]
    public void ALinkGivesFocusBackBeforeItHides()
    {
        Assert.Contains("Dialog.Dismissing += () => Dismissing?.Invoke();", Read("LinkQrDialog.cs.txt"));

        var dialog = Read("SkylineModalDialog.cs.txt");
        InOrder(Section(dialog, "public bool Dismiss()", "private static bool IsBackKey("),
            "if (Dismissing is { } restoreFocus)", "DetachFocusBoundary();", "restoreFocus();", "Hide();");
        Assert.Contains("if (_backPressed) Dismiss();", dialog);
        Assert.Contains("Dismiss();", Section(dialog, "case SkylineModalDialogAction.Primary when _primaryDismisses:", "case SkylineModalDialogAction.Primary:"));
    }
}
