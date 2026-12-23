using Bale.Core.Native;

namespace Bale.Core.Settings.HomeSections;

/// <summary>
/// A section's recipe <c>config</c> as canonical JSON (keys sorted, <c>filter_library_ids</c> sorted and unique), so two
/// configs compare by value (silo-apple HomeSectionsEditorModel.normalizedRecipeConfig/matchesRecipe). The keys belong
/// to each recipe, so they are carried through untouched, never renamed. Null means no config was saved; "{}" is an
/// explicitly empty one (SectionOverrideWrite.config). The canonical form is made in native/bale-core
/// (home_sections/config.rs).
/// </summary>
public static class SectionConfig
{
    /// <summary>Sorted keys and a sorted, de-duplicated integer <c>filter_library_ids</c>; null for null or blank input.</summary>
    public static string? Canonical(string? json) => BaleCoreHomeSections.Canonical(json);

    /// <summary>A config holding one string member.</summary>
    public static string Single(string key, string value) => BaleCoreHomeSections.SingleConfig(key, value);

    /// <summary>A string member of the config, or null.</summary>
    public static string? String(string? json, string key) => BaleCoreHomeSections.ConfigString(json, key);
}
