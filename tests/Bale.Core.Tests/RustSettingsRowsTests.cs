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
