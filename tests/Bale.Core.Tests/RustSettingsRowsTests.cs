using System.Text.Json;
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
            ]),
            new("About", []),
        ];
        using var json = JsonDocument.Parse(RustSettingsRows.Json("Settings", categories));
        var root = json.RootElement;
        Assert.Equal("Settings", root.GetProperty("title").GetString());
        var list = root.GetProperty("categories").EnumerateArray().ToList();
        Assert.Equal(["Playback", "About"], list.Select(c => c.GetProperty("label").GetString()));
        var lines = list[0].GetProperty("lines").EnumerateArray().ToList();
        Assert.Equal(["header", "row"], lines.Select(l => l.GetProperty("kind").GetString()));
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
