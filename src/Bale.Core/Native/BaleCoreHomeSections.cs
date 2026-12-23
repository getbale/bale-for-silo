using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Settings.HomeSections;

namespace Bale.Core.Native;

/// <summary>
/// Slice 21 (docs/rust-port.md): Customize Home's rules in native/bale-core/src/home_sections.rs. Rows cross as the
/// fields a rule reads and come back as indexes, so records that don't change stay the same instances.
/// </summary>
internal static class BaleCoreHomeSections
{
    private static BaleCoreHomeSectionsJson Json => BaleCoreHomeSectionsJson.Default;

    public static string? Canonical(string? json) => json is null ? null : Read(
        BaleCoreNative.Call("home_sections.canonical_config", json, Json.String, Json.ConfigText), json);

    /// <summary>The recipes Add row offers when the server's own can't be read (settings_calls/row_choices.rs).</summary>
    public static RecipeChoice[] CuratedRecipes() =>
        BaleCoreNative.Call("home_sections.curated_recipes", _ => { }, Json.RecipeChoiceArray);

    public static string? ConfigString(string? json, string key) => json is null ? null : Read(
        BaleCoreNative.Call("home_sections.config_string", writer =>
        {
            writer.WriteString("json", json);
            writer.WriteString("key", key);
        }, Json.ConfigText), json);

    public static string SingleConfig(string key, string value) =>
        BaleCoreNative.Call("home_sections.single_config", writer =>
        {
            writer.WriteString("key", key);
            writer.WriteString("value", value);
        }, Json.String);

    /// <summary>The facts of every given row, in one call.</summary>
    public static RowFacts[] Facts(IReadOnlyList<ProfileSectionRow> rows) =>
        BaleCoreNative.Call("home_sections.row_facts",
            rows.Select(row => new RowFactsArgs(row.SectionType, row.Title, row.DefaultTitle, row.Config)).ToArray(),
            Json.RowFactsArgsArray, Json.RowFactsArray);

    public static long NextAppendPosition(IReadOnlyList<ProfileSectionRow> rows) =>
        BaleCoreNative.Call("home_sections.next_append_position", rows.Select(row => row.Position).ToArray(), Json.Int64Array, Json.Int64);

    /// <summary>
    /// The rows after a move, show/hide or removal, or null when it changes nothing. <paramref name="kind"/> is a name of
    /// the Rust enum Action; <paramref name="argument"/> writes its field, if it has one.
    /// </summary>
    public static IReadOnlyList<ProfileSectionRow>? Edit(IReadOnlyList<ProfileSectionRow> rows, string id, string kind,
        Action<Utf8JsonWriter>? argument = null)
    {
        var edit = BaleCoreNative.Call("home_sections.edit", writer =>
        {
            writer.WriteStartArray("rows");
            foreach (var row in rows)
            {
                writer.WriteStartObject();
                writer.WriteString("id", row.Id);
                writer.WriteBoolean("hidden", row.Hidden);
                writer.WriteBoolean("is_custom", row.IsCustom);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteString("id", id);
            writer.WriteStartObject("action");
            writer.WriteString("kind", kind);
            argument?.Invoke(writer);
            writer.WriteEndObject();
        }, Json.RowEdit);
        return edit?.Order.Select(index => index == edit.Toggled ? rows[index] with { Hidden = !rows[index].Hidden } : rows[index]).ToList();
    }

    public static RowAddition AddRecipe(IReadOnlyList<ProfileSectionRow> rows, string title, string sectionType, string? config) =>
        Add(rows, title, config, writer =>
        {
            writer.WriteString("kind", "recipe");
            writer.WriteString("section_type", sectionType);
            writer.Text("config", config);
        });

    public static RowAddition AddCollection(IReadOnlyList<ProfileSectionRow> rows, string title, string collectionId, bool isUserCollection) =>
        Add(rows, title, null, writer =>
        {
            writer.WriteString("kind", "collection");
            writer.WriteString("id", collectionId);
            writer.WriteBoolean("user", isUserCollection);
        });

    private static RowAddition Add(IReadOnlyList<ProfileSectionRow> rows, string title, string? config, Action<Utf8JsonWriter> addition)
    {
        var outcome = BaleCoreNative.Call("home_sections.add", writer =>
        {
            writer.WriteStartArray("rows");
            foreach (var row in rows)
            {
                writer.WriteStartObject();
                writer.WriteString("id", row.Id);
                writer.WriteString("section_type", row.SectionType);
                writer.WriteString("title", row.Title);
                writer.WriteString("default_title", row.DefaultTitle);
                writer.WriteBoolean("featured", row.Featured);
                writer.WriteNumber("item_limit", row.ItemLimit);
                writer.WriteBoolean("hidden", row.Hidden);
                writer.WriteNumber("position", row.Position);
                writer.Text("config", row.Config);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteString("title", title);
            writer.WriteStartObject("addition");
            addition(writer);
            writer.WriteEndObject();
        }, Json.RowAddition);
        return outcome.Kind == "invalid_config" ? throw Unreadable(outcome.Row is { } index ? rows[index].Config : config) : outcome;
    }

    public static IReadOnlyList<SectionOverrideEntry> Overrides(IReadOnlyList<ProfileSectionRow> rows,
        IReadOnlyList<ProfileSectionRow> baseline, IReadOnlyList<SectionOverrideEntry> saved, Func<string> newId)
    {
        var entries = BaleCoreNative.Call("home_sections.overrides", writer =>
        {
            writer.WriteStartArray("rows");
            foreach (var row in rows)
            {
                writer.WriteStartObject();
                writer.WriteString("id", row.Id);
                writer.WriteBoolean("is_custom", row.IsCustom);
                writer.WriteBoolean("hidden", row.Hidden);
                writer.WriteNumber("position", row.Position);
                writer.WriteBoolean("featured", row.Featured);
                writer.WriteNumber("item_limit", row.ItemLimit);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.Strings("baseline", baseline.Select(row => row.Id));
            writer.WriteStartArray("saved");
            foreach (var entry in saved)
            {
                writer.WriteStartObject();
                writer.WriteString("id", entry.Id);
                writer.WriteString("section_id", entry.SectionId);
                writer.Number("position", entry.Position);
                writer.WriteBoolean("is_user_added", entry.IsUserAdded);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
        }, Json.OverrideStepArray);
        // In order, so ids are made in the order of the entries that need one.
        var result = new List<SectionOverrideEntry>(entries.Length);
        foreach (var entry in entries) result.Add(Build(entry));
        return result;

        SectionOverrideEntry Build(OverrideStep step)
        {
            if (step.Kind == "keep") return saved[step.Saved];
            var row = rows[step.Row];
            return step.Kind switch
            {
                "update" => saved[step.Saved] with
                {
                    Id = step.NewId ? newId() : saved[step.Saved].Id,
                    Position = step.Position,
                    Hidden = row.Hidden,
                },
                "add_custom" => new SectionOverrideEntry(step.NewId ? newId() : row.Id, string.Empty, step.Position, row.Hidden)
                {
                    Featured = step.Featured,
                    ItemLimit = step.ItemLimit,
                    IsUserAdded = true,
                    UserSectionType = row.SectionType,
                    UserTitle = row.Title,
                    UserConfig = row.Config,
                },
                "add_admin" => new SectionOverrideEntry(newId(), row.Id, step.Position, row.Hidden),
                _ => throw new InvalidDataException("home_sections: unexpected override from bale_core"),
            };
        }
    }

    /// <summary>The value read from <paramref name="json"/>, or the exception that reading it raises.</summary>
    public static string? Read(ConfigText result, string? json) => result.Invalid ? throw Unreadable(json) : result.Text;

    // Parsing it again raises System.Text.Json's own exception; what it parses has a broken string or isn't an object.
    private static InvalidOperationException Unreadable(string? json)
    {
        using var document = JsonDocument.Parse(json ?? string.Empty);
        return new InvalidOperationException("A Home section's config can't be read.");
    }
}

/// <summary>A value read from a section's config, or the note that the config can't be read.</summary>
internal sealed record ConfigText(string? Text, bool Invalid);

internal sealed record RowFactsArgs(string SectionType, string Title, string DefaultTitle, string? Config);

/// <summary>What is read of a row again and again: its title on screen, and what its config says.</summary>
internal sealed record RowFacts(string DisplayTitle, bool IsCollection, ConfigText Config, ConfigText UserCollectionId, ConfigText LibraryCollectionId);

/// <summary>The new order as indexes into the old rows, and the old row whose hidden flag flips.</summary>
internal sealed record RowEdit(int[] Order, int? Toggled);

/// <summary>"none", "show" (the hidden <see cref="Row"/>) or "append" (a new row with this position and config).</summary>
internal sealed record RowAddition(string Kind, int? Row = null, long Position = 0, string? Config = null);

internal sealed record OverrideStep(string Kind, int Row = -1, int Saved = -1, bool NewId = false, long? Position = null,
    bool? Featured = null, long? ItemLimit = null);

/// <summary>
/// A row's <see cref="RowFacts"/>, kept on the record with the fields they came from, because <c>with</c> copies this
/// too. All caches are equal, so it never takes part in the record's value equality.
/// </summary>
internal struct RowFactsCache : IEquatable<RowFactsCache>
{
    private sealed record Entry(RowFactsArgs Source, RowFacts Facts);

    private Entry? _entry;

    public readonly RowFacts? For(ProfileSectionRow row) => _entry is { Source: var source } entry
        && source.Title == row.Title && source.DefaultTitle == row.DefaultTitle && source.SectionType == row.SectionType
        && source.Config == row.Config ? entry.Facts : null;

    public void Set(ProfileSectionRow row, RowFacts facts) =>
        _entry = new Entry(new RowFactsArgs(row.SectionType, row.Title, row.DefaultTitle, row.Config), facts);

    public readonly bool Equals(RowFactsCache other) => true;
    public override readonly bool Equals(object? other) => other is RowFactsCache;
    public override readonly int GetHashCode() => 0;
}

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow, RespectRequiredConstructorParameters = true)]
[JsonSerializable(typeof(long[]))]
[JsonSerializable(typeof(ConfigText))]
[JsonSerializable(typeof(RecipeChoice[]))]
[JsonSerializable(typeof(RowFactsArgs[]))]
[JsonSerializable(typeof(RowFacts[]))]
[JsonSerializable(typeof(RowEdit))]
[JsonSerializable(typeof(RowAddition))]
[JsonSerializable(typeof(OverrideStep[]))]
internal sealed partial class BaleCoreHomeSectionsJson : JsonSerializerContext;
