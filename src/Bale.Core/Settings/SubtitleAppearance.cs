using Bale.Core.Native;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Settings;

/// <summary>The appearance's size ladder (subtitle-appearance.json fontSize).</summary>
public enum SubtitleFontSize { Small, Medium, Large, XLarge, XXLarge }

/// <summary>What sits behind or around the text (subtitle-appearance.json backgroundStyle).</summary>
public enum SubtitleBackgroundStyle { None, Box, Shadow, Outline }

/// <summary>Where cues sit (subtitle-appearance.json position).</summary>
public enum SubtitlePosition { Bottom, LowerThird, Top }

/// <summary>
/// <c>playback.subtitle_appearance</c>: how text subtitles are drawn (settings contract schema subtitle-appearance.json;
/// silo-android shared SubtitleAppearance.kt). A stored value is a sparse override merged over the contract's complete
/// default (<see cref="Default"/>); the scopes do not merge (a device value replaces the profile's object).
/// </summary>
public sealed record SubtitleAppearance(
    SubtitleFontSize FontSize = SubtitleFontSize.Large,
    string FontFamily = SubtitleAppearance.SansSerif,
    string FontColor = "#ffffff",
    int TextOpacity = 100,
    string BackgroundColor = "#000000",
    SubtitleBackgroundStyle BackgroundStyle = SubtitleBackgroundStyle.Box,
    int BackgroundOpacity = 75,
    bool TextOutline = false,
    string TextOutlineColor = "#000000",
    SubtitlePosition Position = SubtitlePosition.Bottom)
{
    public const string Key = "playback.subtitle_appearance";

    public const string SansSerif = "sans-serif";
    public const string Serif = "serif";
    public const string Monospace = "monospace";

    /// <summary>
    /// The manifest's default_value: a 75% black box since contract revision 6, which every client should adopt for
    /// sparse decoding (Android's local fallback still says shadow; the server sends the complete default either way).
    /// </summary>
    public static SubtitleAppearance Default { get; } = new();

    /// <summary>Contract revision 14 added textOpacity; an older server refuses an object that carries it (SubtitleAppearance.kt).</summary>
    public const int TextOpacityRevision = 14;

    /// <summary>SubtitleAppearance.kt supportsTextOpacity: an unknown revision counts as supported.</summary>
    public static bool SupportsTextOpacity(long? contractRevision) => BaleCoreSubtitleAppearance.SupportsTextOpacity(contractRevision);

    /// <summary>SubtitleAppearance.kt sanitized(): hex colours, background opacity 0–100 and text opacity 1–100.</summary>
    public SubtitleAppearance Sanitized() => BaleCoreSubtitleAppearance.Sanitized(this);

    /// <summary>
    /// A stored or effective value: each property present and valid replaces the default's, anything else (a missing
    /// property, a wrong type, a value outside the schema) keeps the default's, so one bad field never drops the rest.
    /// </summary>
    public static SubtitleAppearance FromWire(UntypedNode? node) => BaleCoreSubtitleAppearance.FromWire(node);

    /// <summary>
    /// The complete object a write sends (SubtitleAppearance.kt toJsonString of sanitized()), in the schema's property
    /// order; without textOpacity for a server older than revision 14 (wireObjectForRevision).
    /// </summary>
    public UntypedObject ToWire(bool includeTextOpacity = true)
    {
        var safe = Sanitized();
        var fields = new Dictionary<string, UntypedNode>
        {
            ["fontSize"] = new UntypedString(Wire(safe.FontSize)),
            ["fontFamily"] = new UntypedString(safe.FontFamily),
            ["fontColor"] = new UntypedString(safe.FontColor),
            ["backgroundColor"] = new UntypedString(safe.BackgroundColor),
            ["backgroundStyle"] = new UntypedString(Wire(safe.BackgroundStyle)),
            ["backgroundOpacity"] = new UntypedInteger(safe.BackgroundOpacity),
        };
        if (includeTextOpacity) fields["textOpacity"] = new UntypedInteger(safe.TextOpacity);
        fields["textOutline"] = new UntypedBoolean(safe.TextOutline);
        fields["textOutlineColor"] = new UntypedString(safe.TextOutlineColor);
        fields["position"] = new UntypedString(Wire(safe.Position));
        return new UntypedObject(fields);
    }

    public static string Wire(SubtitleFontSize size) => size switch
    {
        SubtitleFontSize.Small => "small",
        SubtitleFontSize.Medium => "medium",
        SubtitleFontSize.XLarge => "xlarge",
        SubtitleFontSize.XXLarge => "xxlarge",
        _ => "large",
    };

    public static SubtitleFontSize? FontSizeFromWire(string? value) => value switch
    {
        "small" => SubtitleFontSize.Small,
        "medium" => SubtitleFontSize.Medium,
        "large" => SubtitleFontSize.Large,
        "xlarge" => SubtitleFontSize.XLarge,
        "xxlarge" => SubtitleFontSize.XXLarge,
        _ => null,
    };

    public static string Wire(SubtitleBackgroundStyle style) => style switch
    {
        SubtitleBackgroundStyle.None => "none",
        SubtitleBackgroundStyle.Shadow => "shadow",
        SubtitleBackgroundStyle.Outline => "outline",
        _ => "box",
    };

    public static SubtitleBackgroundStyle? BackgroundStyleFromWire(string? value) => value switch
    {
        "none" => SubtitleBackgroundStyle.None,
        "box" => SubtitleBackgroundStyle.Box,
        "shadow" => SubtitleBackgroundStyle.Shadow,
        "outline" => SubtitleBackgroundStyle.Outline,
        _ => null,
    };

    public static string Wire(SubtitlePosition position) => position switch
    {
        SubtitlePosition.LowerThird => "lower-third",
        SubtitlePosition.Top => "top",
        _ => "bottom",
    };

    public static SubtitlePosition? PositionFromWire(string? value) => value switch
    {
        "bottom" => SubtitlePosition.Bottom,
        "lower-third" => SubtitlePosition.LowerThird,
        "top" => SubtitlePosition.Top,
        _ => null,
    };

    /// <summary>A schema hexColor (#rrggbb) in lower case, the spelling the TV palettes use; null otherwise.</summary>
    public static string? Hex(string? value) => BaleCoreSubtitleAppearance.Hex(value);

    /// <summary>The schema's fontFamily: 1–64 characters, no control characters, quotes, separators or brackets.</summary>
    public static bool ValidFamily(string? value) => BaleCoreSubtitleAppearance.ValidFamily(value);

    /// <summary>The red, green and blue of a #rrggbb colour (callers pass a sanitized one).</summary>
    public static (byte Red, byte Green, byte Blue) Rgb(string hex) => BaleCoreSubtitleAppearance.Rgb(hex);
}
