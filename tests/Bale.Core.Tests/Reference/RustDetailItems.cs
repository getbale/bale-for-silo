// The C# original of Request Detail's JSON for bale_ui.dll, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only.
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

/// <summary>One button of Request Detail's action row (ui-pages.md B.2 item 11).</summary>
/// <param name="Kind">request, requesting, request-again, open, status, cancel or follow.</param>
/// <param name="On">Follow: the viewer follows it (bell-off).</param>
internal sealed record RustDetailAction(string Kind, string Label, bool On = false)
{
    /// <summary>The status pill's icon (clock, download or info); null for the other actions.</summary>
    public string? Icon { get; init; }
}

/// <summary>Request Detail's rail.</summary>
/// <param name="Shape">poster.</param>
/// <param name="Roles">A cast card's role under its name, by card: none here.</param>
internal sealed record RustDetailSection(string Title, string? Count, string Shape, IReadOnlyList<RustGridItem> Cards, IReadOnlyList<string> Roles)
{
    /// <summary>Sent to bale_ui: it has cards.</summary>
    public bool Shown => Cards.Count > 0;
}

/// <summary>
/// The JSON of bale_ui.dll's Detail page for Request Detail (native/bale-ui-ffi, `bale_ui_detail_set`): the hero, the action
/// row and the rail.
/// </summary>
internal static class RustDetailItems
{
    /// <summary>`{"badge_style", "hero", "actions", "sections"}`, as `bale_ui_detail_set` reads it.</summary>
    public static string Json(RustLandingHero hero, IReadOnlyList<RustDetailAction> actions, IReadOnlyList<RustDetailSection> sections,
        CardOverlayMetrics? metrics, CardOverlayPreset preset, Func<string, string>? pictureKey = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            RustGridItems.WriteStyle(json, metrics, preset);
            json.WritePropertyName("hero");
            RustLandingItemsReference.WriteHero(json, hero, pictureKey);
            json.WriteStartArray("actions");
            foreach (var action in actions)
            {
                json.WriteStartObject();
                json.WriteString("kind", action.Kind);
                json.WriteString("label", action.Label);
                // Resume's time left and tint: only a title's Play has them.
                json.WriteNull("detail");
                json.WriteNull("progress");
                json.WriteBoolean("on", action.On);
                if (action.Icon is { } icon) json.WriteString("icon", icon);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("sections");
            foreach (var section in sections.Where(section => section.Shown))
            {
                json.WriteStartObject();
                json.WriteString("title", section.Title);
                if (section.Count is { } count) json.WriteString("count", count);
                else json.WriteNull("count");
                json.WriteString("shape", section.Shape);
                json.WriteStartArray("cards");
                for (var i = 0; i < section.Cards.Count; i++)
                {
                    json.WriteStartObject();
                    RustGridItems.WriteItem(json, section.Cards[i], pictureKey);
                    if (i < section.Roles.Count) json.WriteString("role", section.Roles[i]);
                    json.WriteEndObject();
                }
                json.WriteEndArray();
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
