using System.Text;
using System.Text.Json;

namespace Bale.Core.Settings;

/// <summary>
/// The JSON of bale-ui's settings lists (native/bale-native, `bale_ui_settings_set`): Accounts, Change account, and the
/// choice panel of the profile editor (`bale_ui_signin_choice`). The page keeps what the lines say; Rust draws them and
/// moves focus in them.
/// </summary>
public static class RustSettingsRows
{
    /// <summary>A category's label and its visible lines, top to bottom.</summary>
    public sealed record Category(string Label, IReadOnlyList<Line> Lines, bool Plus = false);

    /// <summary>One line of a category: a group header or a row.</summary>
    public sealed record Line(string Kind, string Text, string Value = "", bool Chevron = false, bool Destructive = false,
        bool Locked = false, string Description = "", bool Account = false, string? Initial = null, bool Current = false)
    {
        /// <summary>
        /// Change account's row: <paramref name="initial"/> in the circle (null: `plus`, "Add an account"),
        /// <paramref name="caption"/> at the right, the check when <paramref name="current"/>.
        /// </summary>
        public static Line AccountRow(string name, string caption, string? initial, bool current) =>
            new("row", name, caption, Account: true, Initial: initial, Current: current);

        public static Line Header(string text) => new("header", text);

        /// <summary>A row: <paramref name="description"/> is a locked row's reason when it is locked.</summary>
        public static Line Row(string label, string value, bool chevron, bool destructive, bool locked, string description) =>
            new("row", label, value, chevron, destructive, locked, description);
    }

    /// <summary>
    /// The choice panel: `{"title", "hint", "options": [label, ...], "selected": index | null}`, with `"checks": [index, ...]`
    /// for a panel of switches.
    /// </summary>
    public static string ChoiceJson(SettingsPickerModel model, string hint, Func<string, bool>? isChecked = null)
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
            if (isChecked is not null)
            {
                json.WriteStartArray("checks");
                for (var index = 0; index < model.Options.Count; index++)
                    if (isChecked(model.Options[index].Id)) json.WriteNumberValue(index);
                json.WriteEndArray();
            }
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>
    /// `{"title", "single", "categories": [{"label", "lines": [...]}]}`; <paramref name="single"/>: one column with no
    /// category list (Settings › Accounts), the first category's lines.
    /// </summary>
    public static string Json(string title, IReadOnlyList<Category> categories, bool single = false, bool accounts = false)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", title);
            if (single) json.WriteBoolean("single", true);
            if (accounts) json.WriteBoolean("accounts", true);
            json.WriteStartArray("categories");
            foreach (var category in categories)
            {
                json.WriteStartObject();
                json.WriteString("label", category.Label);
                if (category.Plus) json.WriteBoolean("plus", true);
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
                        if (line.Account)
                        {
                            json.WriteStartObject("account");
                            if (line.Initial is null) json.WriteNull("initial");
                            else json.WriteString("initial", line.Initial);
                            json.WriteBoolean("current", line.Current);
                            json.WriteEndObject();
                        }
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
