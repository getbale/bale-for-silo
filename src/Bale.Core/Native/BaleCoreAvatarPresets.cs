using Bale.Core.Profiles;

namespace Bale.Core.Native;

/// <summary>
/// Slice 24 (docs/rust-port.md): <see cref="ProfileAvatarPresets"/>' tables and rules in
/// native/bale-core/src/avatar_presets.rs.
/// </summary>
internal static class BaleCoreAvatarPresets
{
    public static ProfileAvatarPresets.Style[] Styles() =>
        BaleCoreNative.Call("avatar_presets.styles", _ => { }, BaleCoreJson.Default.AvatarStyles);

    public static ProfileAvatarPresets.Preset[] Batch(string styleId, int batch) =>
        Array.ConvertAll(BaleCoreNative.Call("avatar_presets.batch", writer =>
        {
            writer.WriteString("style_id", styleId);
            writer.WriteNumber("batch", batch);
        }, BaleCoreJson.Default.AvatarPresetDtoArray), preset => preset.ToPreset());

    public static ProfileAvatarPresets.Preset? Parse(string value) =>
        BaleCoreNative.Call("avatar_presets.parse", writer => writer.WriteString("input", value),
            BaleCoreJson.Default.AvatarPresetDto)?.ToPreset();

    public static string EffectiveReference(string styleId, string? selectedSeed, int batch, string name, string? fallbackAvatar) =>
        BaleCoreNative.Call("avatar_presets.effective_reference", writer =>
        {
            writer.WriteString("style_id", styleId);
            writer.Text("selected_seed", selectedSeed);
            writer.WriteNumber("batch", batch);
            writer.Text("name", name);
            writer.Text("fallback_avatar", fallbackAvatar);
        }, BaleCoreJson.Default.String);

    public static uint PreviewTint(string name, string avatar) =>
        BaleCoreNative.Call("avatar_presets.preview_tint", writer =>
        {
            writer.WriteString("name", name);
            writer.WriteString("avatar", avatar);
        }, BaleCoreJson.Default.UInt32);
}

/// <summary>A preset without the public record's computed URL and reference.</summary>
internal sealed record AvatarPresetDto(string StyleId, string Seed)
{
    public ProfileAvatarPresets.Preset ToPreset() => new(StyleId, Seed);
}
