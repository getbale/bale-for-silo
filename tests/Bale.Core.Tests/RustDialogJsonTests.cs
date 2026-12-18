using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class RustDialogJsonTests
{
    // The FFI parser consumes these same payloads in its tests.
    private static void Matches(string file, string json)
    {
        using var expected = JsonDocument.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "DialogData", file)));
        using var actual = JsonDocument.Parse(json);
        Assert.True(JsonElement.DeepEquals(expected.RootElement, actual.RootElement));
    }

    [Fact]
    public void Modal() => Matches("modal.json", RustDialogJson.Modal("Leave Bale?", "Sure?",
        [("Stay", false, true), ("Leave", true, false)], 0, null, (280, 232, 110, 7)));

    [Fact]
    public void Link() => Matches("qr.json", RustDialogJson.Modal("Privacy", null,
        [("Done", false, true)], 0, ("<svg/>", "a", 0), (280, 232, 110, 7)));

    [Fact]
    public void ReaderPreservesEditorialFields()
    {
        const string synopsis = "First paragraph.\n\nSecond paragraph.";
        using var json = JsonDocument.Parse(RustDialogJson.Modal("Reader", null,
            new[] { ("Close", false, true) }, 0, null, (426, 378, 189, 20),
            new SynopsisReaderContent("Reader", "2024", "Tagline", synopsis)));
        var reader = json.RootElement.GetProperty("reader");
        Assert.Equal("2024", reader.GetProperty("facts").GetString());
        Assert.Equal("Tagline", reader.GetProperty("tagline").GetString());
        Assert.Equal(synopsis, reader.GetProperty("synopsis").GetString());
    }

    [Fact]
    public void Pin() => Matches("pin.json", RustDialogJson.Pin("Kid", "Enter your PIN", false, 2,
        200, 14, 0.5, (10, 8, 1), 6, 12, 436207615));

    [Fact]
    public void ScrollingMessageIsMarkedOnlyWhenAsked()
    {
        using var plain = JsonDocument.Parse(RustDialogJson.Modal("Remove?", "Long", new[] { ("Cancel", false, true) }, 0, null,
            (280, 232, 110, 7)));
        Assert.False(plain.RootElement.TryGetProperty("scroll", out _));
        using var scrolled = JsonDocument.Parse(RustDialogJson.Modal("Remove?", "Long", new[] { ("Cancel", false, true) }, 0, null,
            (280, 232, 110, 7), scrollMessage: true));
        Assert.True(scrolled.RootElement.GetProperty("scroll").GetBoolean());
    }
}
