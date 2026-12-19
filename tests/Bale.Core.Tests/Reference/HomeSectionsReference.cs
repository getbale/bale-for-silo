using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Settings.HomeSections;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Tests.Reference;

// C# originals of slice 21 (docs/rust-port.md, Settings/HomeSections) kept for differential testing. The records are the
// app's own; what they computed (DisplayTitle and the collection ids) is in ReferenceSectionRow.

internal static class ReferenceSectionRow
{
    public static string DisplayTitle(ProfileSectionRow row) => row.Title.Trim() is { Length: > 0 } title ? title
        : row.DefaultTitle.Trim() is { Length: > 0 } fallback ? fallback
        : string.Join(' ', row.SectionType.Split('_', StringSplitOptions.RemoveEmptyEntries)
            .Select(word => char.ToUpperInvariant(word[0]) + word[1..].ToLowerInvariant()));

    public static string? UserCollectionId(ProfileSectionRow row) => ReferenceSectionConfig.String(row.Config, "user_collection_id");
    public static string? LibraryCollectionId(ProfileSectionRow row) => ReferenceSectionConfig.String(row.Config, "library_collection_id");
}

internal static class ReferenceSectionConfig
{
    /// <summary>A Kiota additional-data bag (primitives or <see cref="UntypedNode"/> values) as canonical JSON.</summary>
    public static string? FromWire(IDictionary<string, object>? data)
    {
        if (data is null) return null;
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            foreach (var (key, value) in data.OrderBy(pair => pair.Key, StringComparer.Ordinal))
            {
                writer.WritePropertyName(key);
                WriteValue(writer, value);
            }
            writer.WriteEndObject();
        }
        return Canonical(Encoding.UTF8.GetString(stream.ToArray()));
    }

    /// <summary>Canonical JSON back to Kiota values for a write; null stays omitted.</summary>
    public static Dictionary<string, object>? ToWire(string? json)
    {
        if (json is null) return null;
        using var document = JsonDocument.Parse(json);
        return document.RootElement.EnumerateObject().ToDictionary(property => property.Name, property => (object)Node(property.Value),
            StringComparer.Ordinal);
    }

    /// <summary>Sorted keys and a sorted, de-duplicated integer <c>filter_library_ids</c>; null for null or blank input.</summary>
    public static string? Canonical(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return null;
        using var document = JsonDocument.Parse(json);
        if (document.RootElement.ValueKind != JsonValueKind.Object) return null;
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream)) WriteCanonical(writer, document.RootElement, topLevel: true);
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>A config holding one string member.</summary>
    public static string Single(string key, string value)
    {
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteString(key, value);
            writer.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>A string member of the config, or null.</summary>
    public static string? String(string? json, string key)
    {
        if (json is null) return null;
        using var document = JsonDocument.Parse(json);
        return document.RootElement.TryGetProperty(key, out var value) && value.ValueKind == JsonValueKind.String
            && value.GetString() is { Length: > 0 } text ? text : null;
    }

    private static void WriteCanonical(Utf8JsonWriter writer, JsonElement element, bool topLevel)
    {
        switch (element.ValueKind)
        {
            case JsonValueKind.Object:
                writer.WriteStartObject();
                foreach (var property in element.EnumerateObject().OrderBy(property => property.Name, StringComparer.Ordinal))
                {
                    writer.WritePropertyName(property.Name);
                    if (topLevel && property.Name == "filter_library_ids" && LibraryIds(property.Value) is { } ids)
                    {
                        writer.WriteStartArray();
                        foreach (var id in ids) writer.WriteNumberValue(id);
                        writer.WriteEndArray();
                    }
                    else WriteCanonical(writer, property.Value, topLevel: false);
                }
                writer.WriteEndObject();
                break;
            case JsonValueKind.Array:
                writer.WriteStartArray();
                foreach (var item in element.EnumerateArray()) WriteCanonical(writer, item, topLevel: false);
                writer.WriteEndArray();
                break;
            default:
                element.WriteTo(writer);
                break;
        }
    }

    // normalizedRecipeConfig: only an all-integer list is a set; anything else keeps its order.
    private static List<long>? LibraryIds(JsonElement value)
    {
        if (value.ValueKind != JsonValueKind.Array) return null;
        var ids = new List<long>();
        foreach (var item in value.EnumerateArray())
        {
            if (item.ValueKind != JsonValueKind.Number || !item.TryGetInt64(out var id)) return null;
            ids.Add(id);
        }
        return ids.Distinct().Order().ToList();
    }

    private static void WriteValue(Utf8JsonWriter writer, object? value)
    {
        switch (value)
        {
            case null or UntypedNull: writer.WriteNullValue(); break;
            case UntypedObject node:
                writer.WriteStartObject();
                foreach (var (key, item) in node.GetValue())
                {
                    writer.WritePropertyName(key);
                    WriteValue(writer, item);
                }
                writer.WriteEndObject();
                break;
            case UntypedArray node:
                writer.WriteStartArray();
                foreach (var item in node.GetValue()) WriteValue(writer, item);
                writer.WriteEndArray();
                break;
            case UntypedString node: writer.WriteStringValue(node.GetValue()); break;
            case UntypedBoolean node: writer.WriteBooleanValue(node.GetValue()); break;
            case UntypedInteger node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedLong node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedDouble node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedFloat node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedDecimal node: writer.WriteNumberValue(node.GetValue()); break;
            case string text: writer.WriteStringValue(text); break;
            case bool flag: writer.WriteBooleanValue(flag); break;
            case int number: writer.WriteNumberValue(number); break;
            case long number: writer.WriteNumberValue(number); break;
            case double number: writer.WriteNumberValue(number); break;
            case float number: writer.WriteNumberValue(number); break;
            case decimal number: writer.WriteNumberValue(number); break;
            case JsonElement element: element.WriteTo(writer); break;
            default: writer.WriteStringValue(Convert.ToString(value, CultureInfo.InvariantCulture)); break;
        }
    }

    private static UntypedNode Node(JsonElement element) => element.ValueKind switch
    {
        JsonValueKind.Object => new UntypedObject(element.EnumerateObject().ToDictionary(property => property.Name,
            property => Node(property.Value), StringComparer.Ordinal)),
        JsonValueKind.Array => new UntypedArray(element.EnumerateArray().Select(Node).ToList()),
        JsonValueKind.String => new UntypedString(element.GetString()),
        JsonValueKind.True => new UntypedBoolean(true),
        JsonValueKind.False => new UntypedBoolean(false),
        JsonValueKind.Number when element.TryGetInt64(out var number) => new UntypedLong(number),
        JsonValueKind.Number => new UntypedDouble(element.GetDouble()),
        _ => new UntypedNull(),
    };
}

internal static class ReferenceProfileHomeLayout
{
    /// <summary>
    /// The override set to save after the profile reordered, showed/hid, added or removed rows. <paramref name="rows"/>
    /// is the full settings list in its new order with each row's new hidden flag, <paramref name="baseline"/> the list
    /// as last read or saved, <paramref name="saved"/> what the profile saved before.
    /// <para>
    /// The rule (upstream PR 878, web <c>buildSectionOverrides</c>): positions are written only once the profile orders
    /// the page, i.e. when <paramref name="rows"/> changes the order of <paramref name="baseline"/>, a saved admin
    /// override already pins a position, or a newly added row was moved. Until then a show/hide stores only
    /// visibility, and an admin row without a saved override gets one only when it is hidden, so admin changes to the
    /// order keep reaching the profile. User-added rows exist through their override; removing one omits it so the
    /// server deletes it. Saved admin overrides for rows not in <paramref name="rows"/> are kept unchanged.
    /// </para>
    /// </summary>
    public static IReadOnlyList<SectionOverrideEntry> Overrides(IReadOnlyList<ProfileSectionRow> rows,
        IReadOnlyList<ProfileSectionRow> baseline, IReadOnlyList<SectionOverrideEntry> saved, Func<string>? newId = null)
    {
        newId ??= NewId;
        // The server applies the last override saved for a section, so the last one wins here too.
        var savedIndex = new Dictionary<string, int>(StringComparer.Ordinal);
        for (var index = 0; index < saved.Count; index++) savedIndex[MatchKey(saved[index])] = index;

        var ordered = !SharedOrder(rows, baseline).SequenceEqual(SharedOrder(baseline, rows), StringComparer.Ordinal)
            || saved.Any(entry => entry.SectionId.Length > 0 && entry.Position is not null)
            || MovedNewRow(rows, baseline);

        var used = new HashSet<int>();
        var result = new List<SectionOverrideEntry>();
        for (var position = 0; position < rows.Count; position++)
        {
            var row = rows[position];
            var key = row.IsCustom ? "custom:" + row.Id : "section:" + row.Id;
            if (!savedIndex.TryGetValue(key, out var index))
            {
                if (row.IsCustom)
                {
                    // A newly added user row not yet in saved.
                    result.Add(new SectionOverrideEntry(row.Id.Length == 0 ? newId() : row.Id, string.Empty,
                        ordered ? position : row.Position, row.Hidden)
                    {
                        Featured = row.Featured ? true : null,
                        ItemLimit = row.ItemLimit > 0 ? row.ItemLimit : null,
                        IsUserAdded = true,
                        UserSectionType = row.SectionType,
                        UserTitle = row.Title,
                        UserConfig = row.Config,
                    });
                    continue;
                }
                if (!ordered && !row.Hidden) continue;
                result.Add(new SectionOverrideEntry(newId(), row.Id, ordered ? position : null, row.Hidden));
                continue;
            }
            used.Add(index);
            var entry = saved[index];
            if (entry.Id.Length == 0) entry = entry with { Id = newId() };
            if (ordered) entry = entry with { Position = position };
            else if (row.IsCustom && entry.Position is null) entry = entry with { Position = row.Position };
            result.Add(entry with { Hidden = row.Hidden });
        }

        var latest = savedIndex.Values.ToHashSet();
        for (var index = 0; index < saved.Count; index++)
        {
            if (used.Contains(index) || !latest.Contains(index)) continue;
            var entry = saved[index];
            // Removing a user-added row omits its override from the saved set.
            if (entry.IsUserAdded || entry.SectionId.Length == 0) continue;
            result.Add(entry);
        }
        return result;
    }

    /// <summary>One past the highest position on the page (web <c>nextAppendPosition</c>); admin positions can be sparse.</summary>
    public static long NextAppendPosition(IReadOnlyList<ProfileSectionRow> rows) =>
        (rows.Count == 0 ? -1 : rows.Max(row => row.Position)) + 1;

    /// <summary>Any collection row (even hidden) showing <paramref name="collectionId"/>.</summary>
    public static ProfileSectionRow? MatchingCollectionRow(string collectionId, bool isUserCollection, IEnumerable<ProfileSectionRow> rows) =>
        rows.FirstOrDefault(row => IsCollectionType(row.SectionType)
            && (isUserCollection ? ReferenceSectionRow.UserCollectionId(row) : ReferenceSectionRow.LibraryCollectionId(row)) == collectionId);

    /// <summary>A visible collection row showing <paramref name="collectionId"/>.</summary>
    public static ProfileSectionRow? PinnedCollectionRow(string collectionId, bool isUserCollection, IEnumerable<ProfileSectionRow> rows) =>
        MatchingCollectionRow(collectionId, isUserCollection, rows.Where(row => !row.Hidden));

    /// <summary>A new profile-owned collection row (ReferenceProfileHomeLayout.makeCollectionRow).</summary>
    public static ProfileSectionRow MakeCollectionRow(string id, string title, string collectionId, bool isUserCollection,
        long position, long itemLimit = 20, bool featured = false) =>
        new(id, "collection", title)
        {
            DefaultTitle = title,
            Featured = featured,
            ItemLimit = itemLimit,
            IsCustom = true,
            Customized = true,
            Position = position,
            Config = ReferenceSectionConfig.Single(isUserCollection ? "user_collection_id" : "library_collection_id", collectionId),
        };

    public static string NewId() => Guid.NewGuid().ToString("D");

    private static bool IsCollectionType(string type) =>
        type.ToLowerInvariant() is "collection" or "user_collection" or "library_collection";

    // Rows are added at the bottom with rising positions, so any other placement is the profile's own ordering
    // (web movedNewRow).
    private static bool MovedNewRow(IReadOnlyList<ProfileSectionRow> rows, IReadOnlyList<ProfileSectionRow> baseline)
    {
        var known = baseline.Select(row => row.Id).ToHashSet(StringComparer.Ordinal);
        var first = rows.ToList().FindIndex(row => !known.Contains(row.Id));
        if (first < 0) return false;
        long? previous = null;
        for (var index = first; index < rows.Count; index++)
        {
            var row = rows[index];
            if (known.Contains(row.Id)) return true;
            if (previous is { } last && row.Position < last) return true;
            previous = row.Position;
        }
        return false;
    }

    private static IEnumerable<string> SharedOrder(IReadOnlyList<ProfileSectionRow> a, IReadOnlyList<ProfileSectionRow> b)
    {
        var ids = b.Select(row => row.Id).ToHashSet(StringComparer.Ordinal);
        return a.Select(row => row.Id).Where(ids.Contains);
    }

    private static string MatchKey(SectionOverrideEntry entry) =>
        entry.SectionId.Length == 0 ? "custom:" + entry.Id : "section:" + entry.SectionId;
}

internal sealed class ReferenceHomeSectionsEditor
{
    private readonly Func<string> _newId;

    public ReferenceHomeSectionsEditor(IReadOnlyList<ProfileSectionRow> rows, IReadOnlyList<SectionOverrideEntry> saved, Func<string>? newId = null)
    {
        _newId = newId ?? ReferenceProfileHomeLayout.NewId;
        Baseline = rows.ToList();
        Rows = Baseline;
        Saved = saved.ToList();
    }

    /// <summary>The full list in its current order, hidden rows included.</summary>
    public IReadOnlyList<ProfileSectionRow> Rows { get; private set; }

    /// <summary>The list as last read or saved.</summary>
    public IReadOnlyList<ProfileSectionRow> Baseline { get; private set; }

    public IReadOnlyList<SectionOverrideEntry> Saved { get; private set; }

    public IReadOnlyList<ProfileSectionRow> VisibleRows => Rows.Where(row => !row.Hidden).ToList();
    public IReadOnlyList<ProfileSectionRow> HiddenRows => Rows.Where(row => row.Hidden).ToList();

    /// <summary>The page shows the visible group, then the hidden group.</summary>
    public IReadOnlyList<ProfileSectionRow> DisplayRows => VisibleRows.Concat(HiddenRows).ToList();

    public bool HasChanges => !Rows.SequenceEqual(Baseline);

    /// <summary>The override set that saves the current rows (ReferenceProfileHomeLayout's rule).</summary>
    public IReadOnlyList<SectionOverrideEntry> Overrides() => ReferenceProfileHomeLayout.Overrides(Rows, Baseline, Saved, _newId);

    /// <summary>After a successful save the current rows and overrides become the baseline.</summary>
    public void MarkSaved(IReadOnlyList<SectionOverrideEntry> overrides)
    {
        Baseline = Rows;
        Saved = overrides.ToList();
    }

    /// <summary>Puts back rows taken earlier with <see cref="Rows"/> (a grabbed row's Back).</summary>
    public void Restore(IReadOnlyList<ProfileSectionRow> rows) => Rows = rows;

    public bool CanMove(string id, int offset)
    {
        var visible = VisibleRows;
        var index = IndexOf(visible, id);
        return index >= 0 && index + offset >= 0 && index + offset < visible.Count;
    }

    /// <summary>Moves a visible row one place within the visible group (never past its ends).</summary>
    public bool Move(string id, int offset)
    {
        if (offset is not (-1 or 1)) throw new ArgumentOutOfRangeException(nameof(offset));
        return Apply(ReorderVisibleSlots(Rows, visible =>
        {
            var index = IndexOf(visible, id);
            if (index < 0 || index + offset < 0 || index + offset >= visible.Count) return false;
            (visible[index], visible[index + offset]) = (visible[index + offset], visible[index]);
            return true;
        }));
    }

    /// <summary>HomeSectionsEditorModel.moveToTop: a hidden row is shown and put first.</summary>
    public bool MoveToTop(string id)
    {
        var index = IndexOf(Rows, id);
        if (index < 0) return false;
        if (!Rows[index].Hidden)
        {
            return Apply(ReorderVisibleSlots(Rows, visible =>
            {
                var at = IndexOf(visible, id);
                if (at <= 0) return false;
                var row = visible[at];
                visible.RemoveAt(at);
                visible.Insert(0, row);
                return true;
            }));
        }
        var next = Rows.ToList();
        var moved = next[index] with { Hidden = false };
        next.RemoveAt(index);
        next.Insert(0, moved);
        return Apply(next);
    }

    /// <summary>HomeSectionsEditorModel.moveToBottom: to the end of the visible slots, hidden rows stay put.</summary>
    public bool MoveToBottom(string id) => Apply(ReorderVisibleSlots(Rows, visible =>
    {
        var at = IndexOf(visible, id);
        if (at < 0 || at == visible.Count - 1) return false;
        var row = visible[at];
        visible.RemoveAt(at);
        visible.Add(row);
        return true;
    }));

    public bool SetHidden(string id, bool hidden)
    {
        var index = IndexOf(Rows, id);
        if (index < 0 || Rows[index].Hidden == hidden) return false;
        var next = Rows.ToList();
        next[index] = next[index] with { Hidden = hidden };
        return Apply(next);
    }

    /// <summary>Delete row: only rows the profile added (Yours).</summary>
    public bool RemoveCustom(string id)
    {
        var index = IndexOf(Rows, id);
        if (index < 0 || !Rows[index].IsCustom) return false;
        var next = Rows.ToList();
        next.RemoveAt(index);
        return Apply(next);
    }

    /// <summary>
    /// HomeSectionsEditorModel.addRecipeRow: a hidden row of the same recipe, config and title is shown again; otherwise
    /// a new Yours row goes to the end. Returns the id of the row that now shows it, or null when nothing changed.
    /// </summary>
    public string? AddRecipe(string sectionType, string title, string? config)
    {
        config = ReferenceSectionConfig.Canonical(config);
        var hidden = Rows.FirstOrDefault(row => row.Hidden && MatchesRecipe(row, sectionType, config)
            && string.Equals(ReferenceSectionRow.DisplayTitle(row), title, StringComparison.OrdinalIgnoreCase) && row.ItemLimit == 20 && !row.Featured);
        if (hidden is not null) return SetHidden(hidden.Id, false) ? hidden.Id : null;
        var id = _newId();
        Apply(Rows.Append(new ProfileSectionRow(id, sectionType, title)
        {
            DefaultTitle = title,
            IsCustom = true,
            Customized = true,
            Position = ReferenceProfileHomeLayout.NextAppendPosition(Rows),
            Config = config,
        }).ToList());
        return id;
    }

    /// <summary>HomeSectionsEditorModel.addCollectionRow, with the same reuse of a matching hidden row.</summary>
    public string? AddCollection(string collectionId, string title, bool isUserCollection)
    {
        var hidden = Rows.Where(row => row.Hidden).FirstOrDefault(row =>
            ReferenceProfileHomeLayout.MatchingCollectionRow(collectionId, isUserCollection, [row]) is not null
            && string.Equals(ReferenceSectionRow.DisplayTitle(row), title, StringComparison.OrdinalIgnoreCase) && row.ItemLimit == 20 && !row.Featured);
        if (hidden is not null) return SetHidden(hidden.Id, false) ? hidden.Id : null;
        var id = _newId();
        Apply(Rows.Append(ReferenceProfileHomeLayout.MakeCollectionRow(id, title, collectionId, isUserCollection,
            ReferenceProfileHomeLayout.NextAppendPosition(Rows))).ToList());
        return id;
    }

    /// <summary>A visible row already shows this recipe (the picker marks it added).</summary>
    public bool IsRecipePresent(string sectionType, string? config)
    {
        config = ReferenceSectionConfig.Canonical(config);
        return Rows.Any(row => !row.Hidden && MatchesRecipe(row, sectionType, config));
    }

    public bool IsCollectionPresent(string collectionId, bool isUserCollection) =>
        ReferenceProfileHomeLayout.PinnedCollectionRow(collectionId, isUserCollection, Rows) is not null;

    /// <summary>HomeSectionsEditorModel.matchesRecipe: same type (any case) and the same normalized config.</summary>
    public static bool MatchesRecipe(ProfileSectionRow row, string sectionType, string? canonicalConfig) =>
        string.Equals(row.SectionType, sectionType, StringComparison.OrdinalIgnoreCase)
        && string.Equals(ReferenceSectionConfig.Canonical(row.Config), canonicalConfig, StringComparison.Ordinal);

    /// <summary>
    /// HomeSectionsEditorModel.reorderVisibleSlots: reorders only the visible slots of <paramref name="list"/>, keeping
    /// every hidden row at its index. Null when the transform made no change.
    /// </summary>
    public static IReadOnlyList<ProfileSectionRow>? ReorderVisibleSlots(IReadOnlyList<ProfileSectionRow> list,
        Func<List<ProfileSectionRow>, bool> transform)
    {
        var slots = Enumerable.Range(0, list.Count).Where(index => !list[index].Hidden).ToList();
        var visible = slots.Select(index => list[index]).ToList();
        var before = visible.ToList();
        if (!transform(visible) || visible.SequenceEqual(before)) return null;
        var result = list.ToList();
        for (var slot = 0; slot < slots.Count; slot++) result[slots[slot]] = visible[slot];
        return result;
    }

    private bool Apply(IReadOnlyList<ProfileSectionRow>? next)
    {
        if (next is null || next.SequenceEqual(Rows)) return false;
        Rows = next;
        return true;
    }

    private static int IndexOf(IReadOnlyList<ProfileSectionRow> rows, string id)
    {
        for (var index = 0; index < rows.Count; index++) if (rows[index].Id == id) return index;
        return -1;
    }
}
