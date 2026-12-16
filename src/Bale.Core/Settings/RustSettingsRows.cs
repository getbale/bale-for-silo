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
    public sealed record Category(string Label, IReadOnlyList<Line> Lines, bool Plus = false);

    /// <summary>One line of a category: a group header, a row, a row's result, or the subtitle sample.</summary>
    public sealed record Line(string Kind, string Text, string Value = "", bool Chevron = false, bool Destructive = false,
        bool Locked = false, string Description = "", SubtitleAppearance? Look = null, bool Account = false,
        string? Initial = null, bool Current = false)
    {
        /// <summary>
        /// Change account's row: <paramref name="initial"/> in the circle (null: `plus`, "Add an account"),
        /// <paramref name="caption"/> at the right, the check when <paramref name="current"/>.
        /// </summary>
        public static Line AccountRow(string name, string caption, string? initial, bool current) =>
            new("row", name, caption, Account: true, Initial: initial, Current: current);

        public static Line Header(string text) => new("header", text);

        public static Line Result(string text) => new("result", text);

        /// <summary>The caption sample, drawn in <paramref name="look"/> (null: plain text).</summary>
        public static Line Sample(string text, SubtitleAppearance? look = null) => new("sample", text, Look: look);

        /// <summary>A row: <paramref name="description"/> is a locked row's reason when it is locked.</summary>
        public static Line Row(string label, string value, bool chevron, bool destructive, bool locked, string description) =>
            new("row", label, value, chevron, destructive, locked, description);
    }

    /// <summary>The choice panel: `{"title", "hint", "options": [label, ...], "selected": index | null}`.</summary>
    public static string ChoiceJson(SettingsPickerModel model, string hint, string? sample = null,
        Func<string, SubtitleAppearance>? preview = null, Func<string, bool>? isChecked = null)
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
            if (preview is not null)
            {
                // A subtitle look picker: the preview for each option (OptionPanel's preview on focus).
                json.WriteString("sample", sample ?? string.Empty);
                json.WriteStartArray("previews");
                foreach (var option in model.Options) WriteLook(json, preview(option.Id));
                json.WriteEndArray();
            }
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>
    /// The caption sample's look using the text subtitle renderer's effects: `{"font", "size" (epx), "color" (ARGB),
    /// "outline", "shadow", "fill" (ARGB or null), "effect_size" (epx), "position"}`.
    /// </summary>
    public static void WriteLook(Utf8JsonWriter json, SubtitleAppearance appearance)
    {
        var safe = appearance.Sanitized();
        var style = SubtitleTextStyle.For(safe);
        var size = SubtitleAppearanceOptions.PreviewFontSize(safe.FontSize);
        var shadow = style.BorderStyle == 1 && style.Shadow > 0;
        json.WriteStartObject();
        json.WriteString("font", style.FontName);
        json.WriteNumber("size", size);
        json.WriteNumber("effect_size", (shadow ? style.Shadow : style.Outline) * size / style.FontSize);
        json.WriteNumber("color", Argb(safe.FontColor, safe.TextOpacity));
        if (style.Outline > 0)
            json.WriteNumber("outline", Argb(safe.TextOutlineColor, 100));
        else json.WriteNull("outline");
        if (shadow) json.WriteNumber("shadow", Argb(safe.TextOutlineColor, 100));
        else json.WriteNull("shadow");
        if (style.BorderStyle == 4)
            json.WriteNumber("fill", Argb(safe.BackgroundColor, safe.BackgroundOpacity));
        else json.WriteNull("fill");
        json.WriteString("position", safe.Position switch
        {
            SubtitlePosition.Top => "top",
            SubtitlePosition.LowerThird => "lower_third",
            _ => "bottom",
        });
        json.WriteEndObject();
    }

    /// <summary>A #rrggbb colour at a percentage opacity, as SettingsPage.PreviewBrush.</summary>
    public static uint Argb(string hex, int opacityPercent)
    {
        var (red, green, blue) = SubtitleAppearance.Rgb(hex);
        var alpha = (uint)(Math.Clamp(opacityPercent, 0, 100) * 255 / 100);
        return alpha << 24 | (uint)red << 16 | (uint)green << 8 | blue;
    }

    /// <summary>
    /// The accent chooser (ui-pages.md B.2 item 8 Accent colour): `{"title", "swatches": [{"paint", "name"}],
    /// "selected", "custom": {"title", "hint", "colors": [{"argb", "name"}], "selected", "focus", "shades"}}` with Server,
    /// the presets and Custom in the strip and <see cref="Bale.Core.Layout.SettingsAccent.Custom"/> in the panel; the
    /// stored <paramref name="value"/> picks the selected swatch, the custom one with the check and where focus enters.
    /// Each swatch and custom colour carries `sample`, the page gradient's centre colour it would give (PM-Settings-3):
    /// Server's from <paramref name="server"/>, Custom's from the colour its panel opens on.
    /// </summary>
    public static string AccentJson(string? value, string server, string title, string serverName, string customName, string customTitle,
        string customHint)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", title);
            json.WriteStartArray("swatches");
            int focus = Bale.Core.Layout.SettingsAccent.CustomFocus(value);
            Swatch(json, "server", serverName, server);
            foreach (var preset in Bale.Core.Layout.SettingsAccent.Presets)
            {
                json.WriteStartObject();
                json.WriteNumber("paint", Opaque(preset));
                json.WriteString("name", preset);
                json.WriteNumber("sample", Sample(preset));
                json.WriteEndObject();
            }
            Swatch(json, "wheel", customName, Bale.Core.Layout.SettingsAccent.Custom[focus]);
            json.WriteEndArray();
            json.WriteNumber("selected", Bale.Core.Layout.SettingsAccent.SelectedSwatch(value));
            json.WriteStartObject("custom");
            json.WriteString("title", customTitle);
            json.WriteString("hint", customHint);
            json.WriteStartArray("colors");
            foreach (var color in Bale.Core.Layout.SettingsAccent.Custom)
            {
                json.WriteStartObject();
                json.WriteNumber("argb", Opaque(color));
                json.WriteString("name", color);
                json.WriteNumber("sample", Sample(color));
                json.WriteEndObject();
            }
            json.WriteEndArray();
            var stored = Bale.Core.Layout.SettingsAccent.Normalize(value);
            var custom = stored is null ? -1 : Bale.Core.Layout.SettingsAccent.Custom.ToList().IndexOf(stored);
            if (custom < 0) json.WriteNull("selected");
            else json.WriteNumber("selected", custom);
            json.WriteNumber("focus", focus);
            json.WriteNumber("shades", Bale.Core.Layout.SettingsAccent.ShadeCount);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());

        static void Swatch(Utf8JsonWriter json, string paint, string name, string sample)
        {
            json.WriteStartObject();
            json.WriteString("paint", paint);
            json.WriteString("name", name);
            json.WriteNumber("sample", Sample(sample));
            json.WriteEndObject();
        }

        static uint Sample(string hex) => Bale.Core.Layout.AccentMark.GradientCentre(
            Bale.Core.Layout.AccentMark.BackdropFromServerColor(hex));

        static uint Opaque(string hex) => 0xFF000000 | Convert.ToUInt32(hex[1..], 16);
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
                    if (line.Look is { } look)
                    {
                        json.WritePropertyName("look");
                        WriteLook(json, look);
                    }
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
