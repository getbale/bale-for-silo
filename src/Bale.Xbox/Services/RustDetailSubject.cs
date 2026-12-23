using System.Text.Json;

namespace Bale.Xbox.Services;

/// <summary>
/// What a title page event is about: the text of bale_ui's events 1, 3 and 7 (native/bale-ui-ffi/src/lib.rs, "The Detail
/// page"). The events are posted, so their indices can belong to an older drawing; what is named here can't. A member
/// that doesn't apply is null: a card has <paramref name="Row"/> to <paramref name="Slot"/>, a button
/// <paramref name="Action"/>, a season tab <paramref name="Tab"/>.
/// </summary>
/// <param name="Name">What a screen reader says.</param>
/// <param name="Row">The card's section, by its kind; null when the page gave it none.</param>
/// <param name="Item">The card's id; null for the Details facts.</param>
/// <param name="Column">The card's column in its row.</param>
/// <param name="Slot">The visible slot the card rests in, 0 the first.</param>
/// <param name="Action">The button's kind.</param>
/// <param name="Tab">The season's number, or the tab's index when the page gave no number.</param>
/// <param name="Synopsis">The synopsis has focus.</param>
internal sealed record RustDetailSubject(string Name, string? Row = null, string? Item = null, int? Column = null,
    int? Slot = null, string? Action = null, int? Tab = null, bool Synopsis = false)
{
    /// <summary>For an event that names no place.</summary>
    internal static RustDetailSubject None { get; } = new(string.Empty);

    internal static RustDetailSubject Read(string json)
    {
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        return new RustDetailSubject(Text(root, "name") ?? string.Empty, Text(root, "row"), Text(root, "item"),
            Number(root, "column"), Number(root, "slot"), Text(root, "action"), Number(root, "tab"),
            root.TryGetProperty("synopsis", out var synopsis) && synopsis.ValueKind == JsonValueKind.True);
    }

    private static string? Text(JsonElement root, string name) =>
        root.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;

    private static int? Number(JsonElement root, string name) =>
        root.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Number
            && value.TryGetInt32(out var number) ? number : null;
}
