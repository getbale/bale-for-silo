using System.Text.RegularExpressions;
using System.Xml.Linq;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// Every Settings picker is the one shared sheet, Controls/SettingsPickerSheet (TVSettingsPickerSheet,
/// TVSettingsComponents.swift:663-884; TvSettingsPickerSheet), its rows from a Bale.Core SettingsPickerModel. The models are
/// tested directly; the page and sheet compile only on Windows, so their wiring is pinned by source. Per-setting writes are
/// SkipSettingsWiringTests, SdrBrightnessTests and SubtitleSettingsWiringTests.
/// </summary>
public class SettingsPickerWiringTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Controls = "using:Bale.Xbox.Controls";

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
        Assert.Contains("ProfileSelectionButton.Value = ProfileLaunch.Label(automatic);", Read("SettingsPage.cs.txt"));
        Assert.Contains("AddValueRow(account, SettingsTextV2.ProfileLaunch, ProfileSelectionButton, OnProfileSelectionClick);", Read("SettingsRowsV2.txt"));
    }

    [Theory]
    [InlineData("OnProfileSelectionClick", "ProfileLaunch", "ProfileSelectionButton", "ProfileLaunch.Picker(AppSettings.OpenProfileAutomatically)")]
    [InlineData("OnBufferingQualityClick", "BufferingQuality", "BufferingQualityButton", "BufferingQualityModes.Picker(_client?.Settings.BufferingQuality ?? new BufferingQualitySetting())")]
    [InlineData("OnNextUpClick", "NextUp", "NextUpButton", "NextUpPromptChoices.Picker(_client?.Settings.NextUpPromptSeconds ?? new IntegerSetting(NextUpPromptChoices.Default))")]
    [InlineData("OnIntroSkipClick", "IntroSkip", "IntroSkipButton", "IntroSkipModes.Picker(_client?.Settings.IntroSkip ?? new IntroSkipSetting())")]
    [InlineData("OnHardwareDecodingClick", "HardwareDecoding", "HardwareDecodingButton", "HardwareDecoding.Picker(AppSettings.HardwareDecodingMode)")]
    [InlineData("OnSdrBrightnessClick", "SdrBrightness", "SdrBrightnessButton", "SdrBrightness.Picker(AppSettings.SdrWhiteNits)")]
    public void EachPickerRowOpensTheSheetWithItsCoreModel(string handler, string sheet, string row, string model)
    {
        var code = Read("SettingsPage.cs.txt");
        Assert.Contains($"{row}, {handler}", Read("SettingsRowsV2.txt"));
        var click = Section(code, $"private void {handler}(", "\n    }\n");
        // Only while Settings owns the screen, from this row, so Back or a choice returns focus to it.
        Assert.Contains($"if (OwnsSettings) ShowPicker(SettingsSheet.{sheet}, {row},", click);
        Assert.Contains(model, Regex.Replace(click, @"\s+", " "));
        // Each sheet's choice has its write.
        Assert.Contains($"case SettingsSheet.{sheet}", Section(code, "private async void OnPickerChosen(", "public bool OnBack()"));
    }

    [Fact]
    public void OpeningClosingAndChoosingGoThroughOnePath()
    {
        var code = Read("SettingsPage.cs.txt");
        var sheets = Regex.Match(code, @"private enum SettingsSheet \{ ([^}]+) \}").Groups[1].Value.Split(", ");
        Assert.Equal(["ProfileLaunch", "BufferingQuality", "NextUp", "IntroSkip", "HardwareDecoding", "SdrBrightness", "Subtitles"], sheets);
        // Show: remember the row (also as the page's return target), then open the sheet on the model.
        InOrder(Section(code, "private void ShowPicker(", "private void ClosePicker("),
            "_returnTarget = _sheetRow = row;", "_sheet = sheet;", "_subtitlePicker = subtitle;", "ShowChoicesV2(v2.Button, model with { Title = v2.Label.Text }, SettingsTextV2.ChoiceHint, OnPickerChosen, sample, preview);");
        // Close: hide, forget the sheet, focus the row that opened it (TVSettingsView.swift restorePickerFocus).
        InOrder(Section(code, "private void ClosePicker(", "private async void OnPickerChosen("),
            "_sheet = null;", "_subtitlePicker = null;", "if (_sheetRow is { } row) FocusTarget(row);");
        // A choice closes the sheet before anything is written, for every sheet, and an exception is logged, never thrown.
        var chosen = Section(code, "private async void OnPickerChosen(", "public bool OnBack()");
        InOrder(chosen, "if (!OwnsSettings || _sheet is not { } sheet) return;", "ClosePicker();", "switch (sheet)", "Log.Error(\"Settings picker choice\", error);");
        foreach (var sheet in sheets) Assert.Contains($"case SettingsSheet.{sheet}", chosen);
    }

    [Fact]
    public void BackKeysAndFocusStayInsideTheOpenSheet()
    {
        var code = Read("SettingsPage.cs.txt");
        InOrder(Section(code, "public bool OnBack()", "private void OnPreviewKeyDown("),
            "SignOutPrompt.Dismiss()", "ResetPrompt.Dismiss()", "LinkPrompt.Dismiss()", "if (CloseModalV2())", "return BackV2();");
        InOrder(Section(code, "private void OnPreviewKeyDown(", "private void OnPreviewKeyUp("),
            "if (_modalV2 is not null)", "MoveChoiceV2(vertical);",
            "e.Handled = vertical != 0 || horizontal != 0 || e.Key == VirtualKey.Tab;", "return;", "MoveFocusV2(e, vertical, horizontal);");
        Assert.Contains("if (OwnsSettings && _modalV2 is { } modal && !SettingsInput.IsWithin(e.NewFocusedElement, modal))", code);
        InOrder(Section(code, "protected override void OnNavigatedFrom(", "private void OnLoaded("), "CloseModalV2(restore: false);", "_sheet = null;");
        Assert.Contains("Math.Clamp(_choiceIndexV2 + step, 0, _choicesV2.Length - 1)", Read("SettingsChoiceV2.txt"));
    }

    [Fact]
    public void TheSheetShowsAChoicesDetailUnderItsLabel()
    {
        var sheet = XDocument.Parse(Read("SettingsPickerSheet.xaml"));
        var template = sheet.Descendants(Ui + "DataTemplate").Single();
        var button = template.Element(Ui + "Button")!;
        Assert.Equal("{x:Bind Label}", (string?)button.Attribute("AutomationProperties.Name"));
        Assert.Equal("{x:Bind Detail}", (string?)button.Attribute("AutomationProperties.HelpText"));
        var texts = button.Element(Ui + "StackPanel")!.Elements(Ui + "TextBlock").ToList();
        Assert.Equal(2, texts.Count);
        Assert.Equal("{x:Bind Label}", (string?)texts[0].Attribute("Text"));
        Assert.Equal("{StaticResource SkylineSettingsPickerOptionTextStyle}", (string?)texts[0].Attribute("Style"));
        Assert.Equal("{x:Bind Detail}", (string?)texts[1].Attribute("Text"));
        Assert.Equal("{x:Bind DetailVisibility}", (string?)texts[1].Attribute("Visibility"));
        Assert.Equal("{StaticResource SkylineSettingsPickerDetailStyle}", (string?)texts[1].Attribute("Style"));
        // The title is the tvOS sheet title (21 epx Bold), the header the shared one.
        var title = sheet.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == "TitleText");
        Assert.Equal("{StaticResource SkylineSettingsPickerTitleTextStyle}", (string?)title.Attribute("Style"));
        Assert.Contains("new SettingsPickerOptionView(option.Id, option.Label, option.Detail, option.Id == model.SelectedId, index)",
            Regex.Replace(Read("SettingsPickerSheet.cs.txt"), @"\s+", " "));
        var view = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Views", "SettingsViews.cs"));
        Assert.Contains("public string Detail { get; } = detail ?? string.Empty;", view);
        Assert.Contains("public Visibility DetailVisibility => string.IsNullOrEmpty(Detail) ? Visibility.Collapsed : Visibility.Visible;", view);
    }
}
