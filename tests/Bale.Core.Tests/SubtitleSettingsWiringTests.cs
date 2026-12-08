using System.Text.RegularExpressions;
using System.Xml.Linq;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// Settings › Subtitles (TvSettingsScreen.kt:1856–2023). The Xbox app compiles only on Windows, so the layout, the XAML's
/// resources and handlers and the Auto callers are pinned by source here; the reads, writes and mappings are
/// SubtitleSettingsFeedTests and SubtitleAppearanceTests, the renderer's side SubtitleTextStyleWiringTests.
/// </summary>
public class SubtitleSettingsWiringTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Controls = "using:Bale.Xbox.Controls";

    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static XElement Named(XContainer document, string name) =>
        document.Descendants().Single(element => element.Attribute(Xaml + "Name")?.Value == name);

    /// <summary>The focusable rows: the shared value rows and Reset Appearance's destructive button.</summary>
    private static IEnumerable<XElement> RowsOf(XElement parent) =>
        parent.Descendants().Where(element => element.Name == Controls + "SettingsValueRow" || element.Name == Ui + "Button");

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

    private static readonly string[] Rows =
    [
        "SubtitleLanguageButton", "SubtitleModeButton", "ForcedSubtitlesButton", "MatchDeviceButton", "DeviceOnlyButton", "FontSizeButton",
        "FontFamilyButton", "FontColorButton", "TextOpacityButton", "TextOutlineButton", "OutlineColorButton", "BackgroundStyleButton",
        "BackgroundOpacityButton", "BackgroundColorButton", "PositionButton", "ResetAppearanceButton",
    ];

    [Theory]
    [InlineData("SettingsPage.xaml", "SettingsPage.cs.txt")]
    [InlineData("SettingsPickerSheet.xaml", "SettingsPickerSheet.cs.txt")]
    [InlineData("SkylineModalDialog.xaml", "SkylineModalDialog.cs.txt")]
    public void EveryResourceAndHandlerTheXamlNamesExists(string xaml, string code)
    {
        var page = XDocument.Parse(Read(xaml));
        var keys = XDocument.Parse(Read("Skyline.xaml")).Root!.Elements().Select(element => (string?)element.Attribute(Xaml + "Key"))
            .OfType<string>().ToHashSet(StringComparer.Ordinal);
        foreach (var attribute in page.Descendants().Attributes())
        {
            foreach (Match match in Regex.Matches(attribute.Value, @"\{StaticResource ([A-Za-z0-9]+)\}")) Assert.Contains(match.Groups[1].Value, keys);
        }
        var source = Read(code);
        string[] events = ["Click", "Loaded", "GotFocus", "PreviewKeyDown", "PreviewKeyUp", "Tapped"];
        foreach (var attribute in page.Descendants().Attributes().Where(attribute => events.Contains(attribute.Name.LocalName)))
            Assert.Matches(new Regex(@"\bvoid " + Regex.Escape(attribute.Value) + @"\("), source);
    }

    [Fact]
    public void ThePaneHasAndroidsRowsInOrder()
    {
        var rows = Read("SettingsRowsV2.txt");
        InOrder(rows[rows.IndexOf("AddValueRow(subtitles,", StringComparison.Ordinal)..],
            ["SubtitleModeButton", "SubtitleLanguageButton", .. Rows.Skip(2)]);
        var pickers = Regex.Matches(rows, "Tag = \"(\\w+)\"")
            .Select(match => Enum.Parse<SubtitlePicker>(match.Groups[1].Value)).Order();
        Assert.Equal(Enum.GetValues<SubtitlePicker>(), pickers);
        var code = Read("SettingsPage.cs.txt");
        foreach (var row in Rows[..^1]) Assert.Contains(row + ".Value = ", Section(code, "private void UpdateSubtitles()", "private static string OnOff("));
        Assert.Contains("TextOpacityButton.Visibility = Shown(setting.TextOpacitySupported);", code);
        Assert.Contains("_updateSampleV2?.Invoke(effective);", code);
    }

    [Fact]
    public void ThePaneWritesWhatAndroidWrites()
    {
        var code = Read("SettingsPage.cs.txt");
        // A row opens the shared sheet with its picker's Bale.Core model; a choice closes it, then writes.
        Assert.Contains("SubtitleSettingsPickers.Build(picker, settings.Preferences, settings.LanguageSuggestions, settings.Appearance.Value), picker);",
            Section(code, "private void OnSubtitlePickerClick(", "private async Task ChangeSubtitlePickerAsync("));
        InOrder(Section(code, "private async void OnPickerChosen(", "public bool OnBack()"), "var subtitle = _subtitlePicker;", "ClosePicker();",
            "case SettingsSheet.Subtitles when client is not null && subtitle is { } picker: await ChangeSubtitlePickerAsync(client, picker, id);");
        InOrder(Section(code, "private async Task ChangeSubtitlePickerAsync(", "private async void OnForcedSubtitlesClick("),
            "settings.SetLanguageAsync(id)", "settings.SetModeAsync(mode)",
            "SubtitleSettingsPickers.Apply(picker, id, settings.Appearance.Value)", "settings.SetAppearanceAsync(next)");
        Assert.Contains("settings.SetShowForcedAsync(!settings.Preferences.ShowForced)", code);
        Assert.Contains("settings.SetMatchDevice(!settings.MatchDevice)", code);
        Assert.Contains("settings.SetAppearanceOnlyOnThisDeviceAsync(!settings.Appearance.DeviceOverride)", code);
        Assert.Contains("settings.SetAppearanceAsync(appearance with { TextOutline = !appearance.TextOutline })", code);
        InOrder(Section(code, "private async void OnResetAppearanceConfirmed(", "private async Task ChangeSubtitleSettingAsync("),
            "FocusTarget(ResetAppearanceButton);", "client.SubtitleSettings.SetAppearanceAsync(SubtitleAppearance.Default)");
        // TvSettingsConfirmDialog: settings_subtitles_resetTitle / _resetMessage / _resetConfirm.
        Assert.Contains("ResetPrompt.Show(\"Reset subtitle appearance?\", \"This restores every subtitle appearance option to its default.\", \"Reset\");", code);
        Assert.Contains("_ = ReadSubtitlesAsync(client, _profileId);", code);
    }

    [Fact]
    public void ThePickerSheetAndDialogAreTheTvSheets()
    {
        var sheet = XDocument.Parse(Read("SettingsPickerSheet.xaml"));
        Assert.Equal("{StaticResource SkylineSettingsPickerCardStyle}", sheet.Descendants(Ui + "Border").First().Attribute("Style")?.Value);
        Assert.Equal("Collapsed", Named(sheet, "ModalLayer").Attribute("Visibility")?.Value);
        // The rows scroll inside the card; the header does not.
        Assert.Equal("ScrollViewer", Named(sheet, "Options").Parent!.Name.LocalName);
        var template = sheet.Descendants(Ui + "DataTemplate").Single();
        Assert.Equal("views:SettingsPickerOptionView", template.Attribute(Xaml + "DataType")?.Value);
        Assert.Equal("{StaticResource SkylineSettingsPickerOptionStyle}", template.Element(Ui + "Button")?.Attribute("Style")?.Value);
        var sheetCode = Read("SettingsPickerSheet.cs.txt");
        Assert.Contains("VisualStateManager.GoToState(row, view.Selected ? \"Selected\" : \"Unselected\", false);", sheetCode);

        var dialog = XDocument.Parse(Read("SkylineModalDialog.xaml"));
        Assert.Equal(["PrimaryButton", "SecondaryButton", "DestructiveButton", "AdditionalDestructiveButton"],
            Named(dialog, "Actions").Elements(Ui + "Button").Select(element => (string?)element.Attribute(Xaml + "Name")));
        Assert.Equal("{StaticResource SkylineDialogDestructiveButtonStyle}", Named(dialog, "DestructiveButton").Attribute("Style")?.Value);
        Assert.Equal("Rectangle", Named(dialog, "ShadowMask").Name.LocalName);
        Assert.Equal("ShadowHost", Named(dialog, "ShadowMask").Parent!.Attribute(Xaml + "Name")?.Value);
        Assert.Contains("focusTarget.Focus(FocusState.Programmatic)", Read("SkylineModalDialog.cs.txt"));
        var theme = XDocument.Parse(Read("Skyline.xaml"));
        var card = theme.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == "SkylineDialogCardStyle");
        Assert.DoesNotContain(card.Elements(Ui + "Setter"), setter => setter.Attribute("Property")?.Value == "Width");
    }

    [Fact]
    public void DetailAndUpNextStartAutoFromTheSubtitleSettings()
    {
        var detail = Read("DetailPage.AutomaticAudio.cs.txt");
        InOrder(detail, "client.SubtitleSettings.ReadPreferencesAsync(_pageCancellation)", "client.GetProfilesAsync(_pageCancellation)",
            "_subtitleAutoContext = SubtitlePreferences.AutoContextFor(resolved, profile);");
        Assert.DoesNotContain("new(profile.SubtitleLanguage", detail);
        var upNext = Section(Read("PlayerPage.UpNext.cs.txt"), "private static async Task<PlaybackSelection> NextEpisodeSelectionAsync(",
            "private async Task AdvanceToNextAsync(");
        InOrder(upNext, "attempt.Client.SubtitleSettings.ReadPreferencesAsync()", "attempt.Client.GetProfilesAsync()",
            "SubtitlePreferences.AutoContextFor(await preferences, profile)");
        Assert.DoesNotContain("new(profile.SubtitleLanguage", upNext);
    }

    [Fact]
    public void TheConsoleCaptionReaderLogsNoText()
    {
        var captions = Read("SystemCaptions.cs.txt");
        Assert.DoesNotContain("ex.Message", captions);
        Assert.DoesNotContain("#if DEBUG_SERVER", captions);
    }
}
