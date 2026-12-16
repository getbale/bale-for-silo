using System.Text.Json;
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
    public void Pin() => Matches("pin.json", RustDialogJson.Pin("Kid", "Enter your PIN", false, 2,
        (1, 2, 3, 4), (5, 6, 7, 8), (10, 8, 1), 6, 12, 436207615));
}
