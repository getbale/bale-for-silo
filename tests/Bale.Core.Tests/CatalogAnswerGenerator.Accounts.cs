using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

// The answers to a login's calls.
internal sealed partial class CatalogAnswerGenerator
{
    /// <summary>
    /// One answer for all of them: a login, an account, a list of profiles or libraries, a PIN's check. Not a number that isn't
    /// whole: the generated client fails on it.
    /// </summary>
    public string Account()
    {
        var answer = new JsonObject { ["unknown_field"] = new JsonArray(1, "x", null, new JsonObject()) };
        foreach (var name in new[] { "access_token", "refresh_token" }) Set(answer, name, 85, () => Text());
        Set(answer, "expires_in", 80, () => Pick(-1, 0, 1, 3600, 86_400));
        Set(answer, "username", 80, () => Text());
        SetName(answer, "role", "admin", "user", "Admin", " USER ", "owner", "", " ", null);
        Set(answer, "valid", 80, () => Pick(true, true, false));
        Set(answer, "profile_token", 80, () => Text());
        Set(answer, "max_profiles", 70, () => Pick(Integers));
        Set(answer, "items", 90, () =>
        {
            var items = new JsonArray();
            for (var count = rng.Next(6); count > 0; count--) items.Add(Chance(8) ? Pick<JsonNode?>(null, 7, "text", new JsonArray()) : Household());
            return items;
        });
        // Also a single profile's own fields, for the answer to its change.
        foreach (var (name, value) in Household()) answer[name] = value?.DeepClone();
        return answer.ToJsonString();
    }

    /// <summary>
    /// One of a fixed set of names. Never anything that is no text, nor a number in a text: the generated client fails on the
    /// first, and takes the second for a place in the set.
    /// </summary>
    private void SetName(JsonObject target, string name, params string?[] names)
    {
        if (Chance(85)) target[name] = Pick(names);
    }

    /// <summary>A profile that is a library too.</summary>
    private JsonObject Household()
    {
        var entry = new JsonObject { ["created_at"] = "2026-12-23T12:00:00Z" };
        foreach (var name in new[] { "id", "name", "avatar", "avatar_url", "max_content_rating", "quality_preference", "language", "subtitle_language", "subtitle_mode" })
            Set(entry, name, 75, () => Text());
        foreach (var name in new[] { "has_pin", "is_primary", "is_child", "library_restrictions_enabled", "show_forced_subtitles" })
            Set(entry, name, 75, () => Pick(true, false));
        Set(entry, "type", 85, () => Pick(Types));
        Set(entry, "sort_order", 70, () => Pick(Integers));
        Set(entry, "allowed_library_ids", 70, () => new JsonArray(Enumerable.Range(0, rng.Next(4))
            .Select(_ => Chance(10) ? Pick<JsonNode?>(null, 7, new JsonObject()) : Text()).ToArray<JsonNode?>()));
        return entry;
    }
}
