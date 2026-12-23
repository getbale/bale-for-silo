using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Tests.Reference;

/// <summary>C# original of slice 18 (docs/rust-port.md, Settings/SubtitleAppearance.cs) kept for differential testing.</summary>
internal static partial class ReferenceSubtitleAppearance
{
    private static SubtitleAppearance Default => SubtitleAppearance.Default;

    public static bool SupportsTextOpacity(long? contractRevision) => contractRevision is not { } revision || revision >= 14;

    public static SubtitleAppearance Sanitized(SubtitleAppearance value) => value with
    {
        FontFamily = ValidFamily(value.FontFamily) ? value.FontFamily : Default.FontFamily,
        FontColor = Hex(value.FontColor) ?? Default.FontColor,
        BackgroundColor = Hex(value.BackgroundColor) ?? Default.BackgroundColor,
        TextOutlineColor = Hex(value.TextOutlineColor) ?? Default.TextOutlineColor,
        BackgroundOpacity = Math.Clamp(value.BackgroundOpacity, 0, 100),
        TextOpacity = Math.Clamp(value.TextOpacity, 1, 100),
    };

    public static SubtitleAppearance FromWire(UntypedNode? node)
    {
        if (node is not UntypedObject value) return Default;
        var fields = value.GetValue();
        var appearance = Default;
        if (Text(fields, "fontSize") is { } size && SubtitleAppearance.FontSizeFromWire(size) is { } fontSize) appearance = appearance with { FontSize = fontSize };
        if (Text(fields, "fontFamily") is { } family && ValidFamily(family)) appearance = appearance with { FontFamily = family };
        if (Hex(Text(fields, "fontColor")) is { } fontColor) appearance = appearance with { FontColor = fontColor };
        if (Hex(Text(fields, "backgroundColor")) is { } background) appearance = appearance with { BackgroundColor = background };
        if (Text(fields, "backgroundStyle") is { } style && SubtitleAppearance.BackgroundStyleFromWire(style) is { } backgroundStyle)
            appearance = appearance with { BackgroundStyle = backgroundStyle };
        if (Number(fields, "backgroundOpacity") is { } backgroundOpacity) appearance = appearance with { BackgroundOpacity = (int)Math.Clamp(backgroundOpacity, 0, 100) };
        if (Number(fields, "textOpacity") is { } textOpacity) appearance = appearance with { TextOpacity = (int)Math.Clamp(textOpacity, 1, 100) };
        if (fields.TryGetValue("textOutline", out var outline) && SettingValueReference.Boolean(outline) is { } textOutline)
            appearance = appearance with { TextOutline = textOutline };
        if (Hex(Text(fields, "textOutlineColor")) is { } outlineColor) appearance = appearance with { TextOutlineColor = outlineColor };
        if (Text(fields, "position") is { } position && SubtitleAppearance.PositionFromWire(position) is { } subtitlePosition)
            appearance = appearance with { Position = subtitlePosition };
        return appearance;
    }

    /// <summary>
    /// The complete object a write sends (SubtitleAppearance.kt toJsonString of sanitized()), in the schema's property
    /// order; without textOpacity for a server older than revision 14 (wireObjectForRevision).
    /// </summary>
    public static UntypedObject ToWire(SubtitleAppearance appearance, bool includeTextOpacity)
    {
        var safe = Sanitized(appearance);
        var fields = new Dictionary<string, UntypedNode>
        {
            ["fontSize"] = new UntypedString(SubtitleAppearance.Wire(safe.FontSize)),
            ["fontFamily"] = new UntypedString(safe.FontFamily),
            ["fontColor"] = new UntypedString(safe.FontColor),
            ["backgroundColor"] = new UntypedString(safe.BackgroundColor),
            ["backgroundStyle"] = new UntypedString(SubtitleAppearance.Wire(safe.BackgroundStyle)),
            ["backgroundOpacity"] = new UntypedInteger(safe.BackgroundOpacity),
        };
        if (includeTextOpacity) fields["textOpacity"] = new UntypedInteger(safe.TextOpacity);
        fields["textOutline"] = new UntypedBoolean(safe.TextOutline);
        fields["textOutlineColor"] = new UntypedString(safe.TextOutlineColor);
        fields["position"] = new UntypedString(SubtitleAppearance.Wire(safe.Position));
        return new UntypedObject(fields);
    }

    /// <summary>A schema hexColor (#rrggbb) in lower case, the spelling the TV palettes use; null otherwise.</summary>
    public static string? Hex(string? value) => value is not null && HexColor().IsMatch(value) ? value.ToLowerInvariant() : null;

    /// <summary>The schema's fontFamily: 1–64 characters, no control characters, quotes, separators or brackets.</summary>
    public static bool ValidFamily(string? value) => value is { Length: > 0 and <= 64 } && FamilyName().IsMatch(value);

    private static string? Text(IDictionary<string, UntypedNode> fields, string name) =>
        fields.TryGetValue(name, out var node) ? SettingValueReference.Text(node) : null;

    private static long? Number(IDictionary<string, UntypedNode> fields, string name) =>
        fields.TryGetValue(name, out var node) ? SettingValueReference.Integer(node) : null;

    /// <summary>The red, green and blue of a #rrggbb colour (callers pass a sanitized one).</summary>
    public static (byte Red, byte Green, byte Blue) Rgb(string hex)
    {
        var value = Hex(hex) ?? "#000000";
        var packed = int.Parse(value.AsSpan(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture);
        return ((byte)(packed >> 16), (byte)(packed >> 8), (byte)packed);
    }

    [GeneratedRegex("^#[0-9a-fA-F]{6}$")]
    private static partial Regex HexColor();

    [GeneratedRegex("^[^\\x00-\\x1f\"'(){};:,\\\\/ ][^\\x00-\\x1f\"'(){};:,\\\\/]*$")]
    private static partial Regex FamilyName();
}
