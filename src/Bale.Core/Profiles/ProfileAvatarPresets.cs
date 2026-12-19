using Bale.Core.Native;

namespace Bale.Core.Profiles;

/// <summary>
/// TvProfileAvatarPresets.kt: the same five styles and deterministic 18-picture batches. The tables and rules are in
/// native/bale-core/src/avatar_presets.rs.
/// </summary>
public static class ProfileAvatarPresets
{
    public sealed record Style(string Id, string Label, string Summary);
    public sealed record Preset(string StyleId, string Seed)
    {
        public string Reference => $"preset:dicebear:{StyleId}:{Seed}";
        public Uri ImageUrl => new($"https://api.dicebear.com/9.x/{Uri.EscapeDataString(StyleId)}/png?seed={Uri.EscapeDataString(Seed)}&size=256");
    }

    public const string DefaultStyleId = "fun-emoji";
    public static IReadOnlyList<Style> Styles { get; } = BaleCoreAvatarPresets.Styles();

    private sealed record Shown(string StyleId, int Batch, IReadOnlyList<Preset> Presets);

    // The last batch asked for: a page asks for the one it shows again and again.
    private static volatile Shown? _shown;

    public static IReadOnlyList<Preset> Batch(string styleId, int batch = 0)
    {
        if (_shown is { } shown && shown.StyleId == styleId && shown.Batch == batch) return shown.Presets;
        var presets = Array.AsReadOnly(BaleCoreAvatarPresets.Batch(styleId, batch));
        _shown = new(styleId, batch, presets);
        return presets;
    }

    public static Preset? Parse(string? value) => value is null ? null : BaleCoreAvatarPresets.Parse(value);

    public static string EffectiveReference(string styleId, string? selectedSeed, int batch, string name, string? fallbackAvatar) =>
        BaleCoreAvatarPresets.EffectiveReference(styleId, selectedSeed, batch, name, fallbackAvatar);

    /// <summary>TvProfileForm.kt profilePreviewTint: Kotlin's UTF-16 hash, not .NET's randomized string hash.</summary>
    public static uint PreviewTint(string name, string avatar) => BaleCoreAvatarPresets.PreviewTint(name, avatar);
}
