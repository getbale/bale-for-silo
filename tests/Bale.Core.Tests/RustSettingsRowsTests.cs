using System.Text.Json;
using Bale.Core.Layout;
using Bale.Core.Settings;
using Xunit;

namespace Bale.Core.Tests;

public sealed class RustSettingsRowsTests
{
    [Fact]
    public void EveryKindOfLineKeepsItsOrderAndFields()
    {
        RustSettingsRows.Category[] categories =
        [
            new("Playback",
            [
                RustSettingsRows.Line.Header("Quality"),
                RustSettingsRows.Line.Row("Buffering Quality", "Auto", chevron: true, destructive: false, locked: false, "What it does"),
                RustSettingsRows.Line.Result("Reset."),
                RustSettingsRows.Line.Sample("Sample"),
            ]),
            new("About", []),
        ];
        using var json = JsonDocument.Parse(RustSettingsRows.Json("Settings", categories));
        var root = json.RootElement;
        Assert.Equal("Settings", root.GetProperty("title").GetString());
        var list = root.GetProperty("categories").EnumerateArray().ToList();
        Assert.Equal(["Playback", "About"], list.Select(c => c.GetProperty("label").GetString()));
        var lines = list[0].GetProperty("lines").EnumerateArray().ToList();
        Assert.Equal(["header", "row", "result", "sample"], lines.Select(l => l.GetProperty("kind").GetString()));
        Assert.Equal("Quality", lines[0].GetProperty("text").GetString());
        var row = lines[1];
        Assert.Equal("Buffering Quality", row.GetProperty("label").GetString());
        Assert.Equal("Auto", row.GetProperty("value").GetString());
        Assert.True(row.GetProperty("chevron").GetBoolean());
        Assert.False(row.GetProperty("destructive").GetBoolean());
        Assert.False(row.GetProperty("locked").GetBoolean());
        Assert.Equal("What it does", row.GetProperty("description").GetString());
        Assert.False(row.TryGetProperty("text", out _));
        Assert.Empty(list[1].GetProperty("lines").EnumerateArray());
    }

    [Fact]
    public void AChoiceNamesItsOptionsAndTheCheckedOne()
    {
        var model = new SettingsPickerModel("Skip Intros", [new("a", "Ask"), new("b", "Always"), new("c", "Never")], "b");
        using var json = JsonDocument.Parse(RustSettingsRows.ChoiceJson(model, "Back closes without a change"));
        var root = json.RootElement;
        Assert.Equal("Skip Intros", root.GetProperty("title").GetString());
        Assert.Equal("Back closes without a change", root.GetProperty("hint").GetString());
        Assert.Equal(["Ask", "Always", "Never"], root.GetProperty("options").EnumerateArray().Select(o => o.GetString()));
        Assert.Equal(1, root.GetProperty("selected").GetInt32());
        using var none = JsonDocument.Parse(RustSettingsRows.ChoiceJson(model with { SelectedId = null }, ""));
        Assert.Equal(JsonValueKind.Null, none.RootElement.GetProperty("selected").ValueKind);
    }

    [Fact]
    public void TheSampleLookIsThePreviewsPaint()
    {
        RustSettingsRows.Category[] categories =
            [new("Subtitles", [RustSettingsRows.Line.Sample("Sample", SubtitleAppearance.Default)])];
        using var json = JsonDocument.Parse(RustSettingsRows.Json("Settings", categories));
        var look = json.RootElement.GetProperty("categories")[0].GetProperty("lines")[0].GetProperty("look");
        Assert.Equal("Arial", look.GetProperty("font").GetString());
        Assert.Equal(SubtitleAppearanceOptions.PreviewFontSize(SubtitleAppearance.Default.FontSize), look.GetProperty("size").GetDouble());
        Assert.Equal(0xFFFFFFFFu, look.GetProperty("color").GetUInt32());
        Assert.Equal(JsonValueKind.Null, look.GetProperty("shadow").ValueKind);
        // The default: a 75 % black box, no outline, at the bottom.
        Assert.Equal(0xBF000000u, look.GetProperty("fill").GetUInt32());
        Assert.Equal(JsonValueKind.Null, look.GetProperty("outline").ValueKind);
        Assert.Equal("bottom", look.GetProperty("position").GetString());
    }

    [Fact]
    public void DropShadowReplacesTheOutlineAndUsesItsColour()
    {
        var appearance = SubtitleAppearance.Default with
        {
            BackgroundStyle = SubtitleBackgroundStyle.Shadow, TextOutline = true, TextOutlineColor = "#123456",
        };
        using var json = JsonDocument.Parse(RustSettingsRows.Json("Settings",
            [new("Subtitles", [RustSettingsRows.Line.Sample("Sample", appearance)])]));
        var look = json.RootElement.GetProperty("categories")[0].GetProperty("lines")[0].GetProperty("look");
        Assert.Equal(JsonValueKind.Null, look.GetProperty("outline").ValueKind);
        Assert.Equal(JsonValueKind.Null, look.GetProperty("fill").ValueKind);
        Assert.Equal(0xFF123456u, look.GetProperty("shadow").GetUInt32());
        Assert.Equal(SubtitleTextStyle.ShadowDepth * look.GetProperty("size").GetDouble() /
            SubtitleTextStyle.FontSizeOf(appearance.FontSize), look.GetProperty("effect_size").GetDouble(), 6);
    }

    [Fact]
    public void ALookPickerSendsAPreviewForEachOption()
    {
        var model = new SettingsPickerModel("Position", [new("bottom", "Bottom"), new("top", "Top")], "bottom");
        using var json = JsonDocument.Parse(RustSettingsRows.ChoiceJson(model, "", "Sample",
            id => SubtitleAppearance.Default with { Position = id == "top" ? SubtitlePosition.Top : SubtitlePosition.Bottom }));
        var root = json.RootElement;
        Assert.Equal("Sample", root.GetProperty("sample").GetString());
        Assert.Equal(["bottom", "top"], root.GetProperty("previews").EnumerateArray().Select(p => p.GetProperty("position").GetString()));
        using var plain = JsonDocument.Parse(RustSettingsRows.ChoiceJson(model, ""));
        Assert.False(plain.RootElement.TryGetProperty("previews", out _));
    }

    [Fact]
    public void TheAccentChooserHasServerThePresetsAndCustom()
    {
        using var json = JsonDocument.Parse(RustSettingsRows.AccentJson("#10B981", "#E3B54B", "Accent colour", "Server", "Custom", "Custom accent", "h"));
        var root = json.RootElement;
        var swatches = root.GetProperty("swatches").EnumerateArray().ToList();
        Assert.Equal(10, swatches.Count);
        Assert.Equal("server", swatches[0].GetProperty("paint").GetString());
        Assert.Equal(0xFF4F46E5u, swatches[1].GetProperty("paint").GetUInt32());
        Assert.Equal("wheel", swatches[9].GetProperty("paint").GetString());
        // #10B981 is the third preset.
        Assert.Equal(3, root.GetProperty("selected").GetInt32());
        var custom = root.GetProperty("custom");
        Assert.Equal(36, custom.GetProperty("colors").GetArrayLength());
        Assert.Equal(JsonValueKind.Null, custom.GetProperty("selected").ValueKind);
        Assert.Equal(1, custom.GetProperty("focus").GetInt32());
        Assert.Equal(3, custom.GetProperty("shades").GetInt32());
        // PM-Settings-3: every swatch carries the page gradient centre its accent would give.
        uint Centre(string hex) => AccentMark.GradientCentre(AccentMark.BackdropFromServerColor(hex));
        Assert.Equal(Centre("#E3B54B"), swatches[0].GetProperty("sample").GetUInt32());
        Assert.Equal(Centre("#4F46E5"), swatches[1].GetProperty("sample").GetUInt32());
        Assert.Equal(Centre(SettingsAccent.Custom[1]), swatches[9].GetProperty("sample").GetUInt32());
        Assert.Equal(Centre(SettingsAccent.Custom[5]), custom.GetProperty("colors")[5].GetProperty("sample").GetUInt32());

        using var stored = JsonDocument.Parse(RustSettingsRows.AccentJson("#22C55E", "#E3B54B", "", "", "", "", ""));
        Assert.Equal(9, stored.RootElement.GetProperty("selected").GetInt32());
        Assert.Equal(16, stored.RootElement.GetProperty("custom").GetProperty("selected").GetInt32());
        Assert.Equal(16, stored.RootElement.GetProperty("custom").GetProperty("focus").GetInt32());
        using var none = JsonDocument.Parse(RustSettingsRows.AccentJson(null, "#E3B54B", "", "", "", "", ""));
        Assert.Equal(0, none.RootElement.GetProperty("selected").GetInt32());
    }

    [Fact]
    public void ChangeAccountRowsCarryTheirMarks()
    {
        var lines = new[]
        {
            RustSettingsRows.Line.AccountRow("ana", "2 profiles", "A", current: true),
            RustSettingsRows.Line.AccountRow("Add an account", "", null, current: false),
        };
        using var json = JsonDocument.Parse(RustSettingsRows.Json("Change account",
            [new("Home", lines), new("Add a server", [], Plus: true)], accounts: true));
        var root = json.RootElement;
        Assert.True(root.GetProperty("accounts").GetBoolean());
        var categories = root.GetProperty("categories");
        Assert.True(categories[1].GetProperty("plus").GetBoolean());
        Assert.False(categories[0].TryGetProperty("plus", out _));
        var first = categories[0].GetProperty("lines")[0];
        Assert.Equal("2 profiles", first.GetProperty("value").GetString());
        Assert.Equal("A", first.GetProperty("account").GetProperty("initial").GetString());
        Assert.True(first.GetProperty("account").GetProperty("current").GetBoolean());
        Assert.Equal(JsonValueKind.Null, categories[0].GetProperty("lines")[1].GetProperty("account").GetProperty("initial").ValueKind);
    }

    [Fact]
    public void OneColumnIsMarkedOnlyWhenAsked()
    {
        var lines = new[] { RustSettingsRows.Line.Header("SERVER"), RustSettingsRows.Line.Row("a", "1 profile", true, false, false, "d") };
        using var single = JsonDocument.Parse(RustSettingsRows.Json("Accounts", [new("Accounts", lines)], single: true));
        Assert.True(single.RootElement.GetProperty("single").GetBoolean());
        using var two = JsonDocument.Parse(RustSettingsRows.Json("Settings", [new("Accounts", lines)]));
        Assert.False(two.RootElement.TryGetProperty("single", out _));
    }

    [Fact]
    public void ALockedRowCarriesItsReasonAsTheDescription()
    {
        RustSettingsRows.Category[] categories =
            [new("Subtitles", [RustSettingsRows.Line.Row("Font Size", "Medium", true, false, locked: true, "Turn off Use Device Settings")])];
        using var json = JsonDocument.Parse(RustSettingsRows.Json("Settings", categories));
        var row = json.RootElement.GetProperty("categories")[0].GetProperty("lines")[0];
        Assert.True(row.GetProperty("locked").GetBoolean());
        Assert.Equal("Turn off Use Device Settings", row.GetProperty("description").GetString());
    }
}
