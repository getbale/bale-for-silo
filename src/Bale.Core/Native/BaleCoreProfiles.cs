using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Profiles;

namespace Bale.Core.Native;

/// <summary>
/// Slice 24 (docs/rust-port.md): the rules of <see cref="ProfileForm"/> and <see cref="ProfileAccessLimits"/> in
/// native/bale-core/src/profile_form.rs. A PIN never crosses, only its length; of the household's other profiles only
/// the id and name do.
/// </summary>
internal static class BaleCoreProfiles
{
    public static string[] Ratings() =>
        BaleCoreNative.Call("profile_access.ratings", _ => { }, BaleCoreJson.Default.StringArray);

    public static string?[] RatingOptions(string? current) =>
        BaleCoreNative.Call("profile_access.rating_options", writer => writer.Text("input", current), BaleCoreJson.Default.StringArray);

    public static string RatingCaption(string? ceiling) =>
        BaleCoreNative.Call("profile_access.rating_caption", writer => writer.Text("input", ceiling), BaleCoreJson.Default.String);

    public static ProfileChildChangeDto WithChild(ProfileAccessLimits access, bool child) =>
        BaleCoreNative.Call("profile_access.with_child", writer =>
        {
            writer.WriteBoolean("child", child);
            writer.Text("max_content_rating", access.MaxContentRating);
            writer.WriteBoolean("library_restrictions_enabled", access.LibraryRestrictionsEnabled);
            writer.WriteBoolean("rating_touched", access.RatingTouched);
            writer.WriteBoolean("libraries_touched", access.LibrariesTouched);
        }, BaleCoreJson.Default.ProfileChildChangeDto);

    public static bool AllowlistChanged(ProfileAccessLimits access, ProfileAccessLimits loaded) =>
        BaleCoreNative.Call("profile_access.allowlist_changed", writer =>
        {
            Access(writer, "access", access);
            Access(writer, "loaded", loaded);
        }, BaleCoreJson.Default.Boolean);

    public static bool NeedsLibrary(ProfileAccessLimits access, ProfileAccessLimits? loaded, IReadOnlySet<string>? assignable) =>
        BaleCoreNative.Call("profile_access.needs_library", writer =>
        {
            Access(writer, "access", access);
            Access(writer, "loaded", loaded);
            Libraries(writer, "assignable", assignable);
        }, BaleCoreJson.Default.Boolean);

    public static string? Validate(string? profileId, string name, IReadOnlyList<Profile> profiles, bool pinEnabled, int pinLength,
        ProfileAccessLimits access, ProfileAccessLimits? loaded, IReadOnlySet<string>? assignable) =>
        BaleCoreNative.Call("profile_form.validate", writer =>
        {
            writer.Text("profile_id", profileId);
            writer.Text("name", name);
            writer.WriteStartArray("profiles");
            foreach (var profile in profiles)
            {
                writer.WriteStartObject();
                writer.Text("id", profile.Id);
                writer.Text("name", profile.Name);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteBoolean("pin_enabled", pinEnabled);
            writer.WriteNumber("pin_length", pinLength);
            Access(writer, "access", access);
            Access(writer, "loaded", loaded);
            Libraries(writer, "assignable", assignable);
        }, BaleCoreJson.Default.String);

    /// <summary>"keep", "set" or "clear".</summary>
    public static string PinChange(bool pinEnabled, int pinLength, bool loadedHasPin) =>
        BaleCoreNative.Call("profile_form.pin_change", writer =>
        {
            writer.WriteBoolean("pin_enabled", pinEnabled);
            writer.WriteNumber("pin_length", pinLength);
            writer.WriteBoolean("loaded_has_pin", loadedHasPin);
        }, BaleCoreJson.Default.String);

    public static ProfileUpdateChangesDto Update(ProfileAccessLimits access, ProfileAccessLimits loaded, IReadOnlySet<string>? assignable) =>
        BaleCoreNative.Call("profile_form.update", writer =>
        {
            Access(writer, "access", access);
            Access(writer, "loaded", loaded);
            Libraries(writer, "assignable", assignable);
        }, BaleCoreJson.Default.ProfileUpdateChangesDto);

    private static void Access(Utf8JsonWriter writer, string name, ProfileAccessLimits? access)
    {
        if (access is null)
        {
            writer.WriteNull(name);
            return;
        }
        writer.WriteStartObject(name);
        writer.Text("max_content_rating", access.MaxContentRating);
        writer.WriteBoolean("library_restrictions_enabled", access.LibraryRestrictionsEnabled);
        writer.Strings("allowed_library_ids", access.AllowedLibraryIds);
        writer.WriteEndObject();
    }

    private static void Libraries(Utf8JsonWriter writer, string name, IReadOnlySet<string>? ids)
    {
        if (ids is null) writer.WriteNull(name);
        else writer.Strings(name, ids);
    }
}

/// <summary>What switching Child does to the limits; <c>Reset</c> is a fresh record.</summary>
internal sealed record ProfileChildChangeDto(bool Reset, string? MaxContentRating, bool LibraryRestrictionsEnabled, bool ClearLibraries);

/// <summary>Which limits an edit sends; null is left out of the request.</summary>
internal sealed record ProfileUpdateChangesDto(string? MaxContentRating, bool ClearRating, bool? LibraryRestrictionsEnabled,
    string[]? AllowedLibraryIds);
