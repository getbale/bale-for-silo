using System.Text;
using System.Text.Json;

namespace Bale.Core.Settings;

/// <summary>
/// The JSON of bale_ui.dll's Settings page (native/bale-ui-ffi, `bale_ui_settings_set`; debug switch rust-settings):
/// SettingsPage's categories and their visible lines as they are now (ui-pages.md B.2 item 8). The page keeps every
/// setting; Rust draws the lines and moves focus in them.
/// </summary>
public static class RustSettingsRows
{
    /// <summary>A category's label and its visible lines, top to bottom.</summary>
    public sealed record Category(string Label, IReadOnlyList<Line> Lines);

    /// <summary>One line of a category: a group header, a row, a row's result, or the subtitle sample.</summary>
    public sealed record Line(string Kind, string Text, string Value = "", bool Chevron = false, bool Destructive = false,
        bool Locked = false, string Description = "")
    {
        public static Line Header(string text) => new("header", text);

        public static Line Result(string text) => new("result", text);

        public static Line Sample(string text) => new("sample", text);

        /// <summary>A row: <paramref name="description"/> is a locked row's reason when it is locked.</summary>
        public static Line Row(string label, string value, bool chevron, bool destructive, bool locked, string description) =>
            new("row", label, value, chevron, destructive, locked, description);
    }

    /// <summary>The choice panel: `{"title", "hint", "options": [label, ...], "selected": index | null}`.</summary>
    public static string ChoiceJson(SettingsPickerModel model, string hint)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", model.Title);
            json.WriteString("hint", hint);
            json.WriteStartArray("options");
            foreach (var option in model.Options) json.WriteStringValue(option.Label);
            json.WriteEndArray();
            var selected = model.Options.ToList().FindIndex(option => option.Id == model.SelectedId);
            if (selected < 0) json.WriteNull("selected");
            else json.WriteNumber("selected", selected);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>`{"title", "categories": [{"label", "lines": [...]}]}`.</summary>
    public static string Json(string title, IReadOnlyList<Category> categories)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", title);
            json.WriteStartArray("categories");
            foreach (var category in categories)
            {
                json.WriteStartObject();
                json.WriteString("label", category.Label);
                json.WriteStartArray("lines");
                foreach (var line in category.Lines)
                {
                    json.WriteStartObject();
                    json.WriteString("kind", line.Kind);
                    if (line.Kind == "row")
                    {
                        json.WriteString("label", line.Text);
                        json.WriteString("value", line.Value);
                        json.WriteBoolean("chevron", line.Chevron);
                        json.WriteBoolean("destructive", line.Destructive);
                        json.WriteBoolean("locked", line.Locked);
                        json.WriteString("description", line.Description);
                    }
                    else json.WriteString("text", line.Text);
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
