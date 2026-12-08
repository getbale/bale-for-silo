namespace Bale.Core.Settings.HomeSections;

/// <summary>
/// silo-apple APIv2ProfileSectionSetting (<c>ProfileSectionSetting</c>): one row as the acting profile sees it, hidden
/// rows included. <see cref="Id"/> is the admin section id, or for a row the profile built itself (<see cref="IsCustom"/>)
/// the id of its own override. <see cref="Config"/> is canonical JSON (<see cref="SectionConfig"/>).
/// </summary>
public sealed record ProfileSectionRow(string Id, string SectionType, string Title)
{
    public string DefaultTitle { get; init; } = string.Empty;
    public bool Featured { get; init; }
    public long ItemLimit { get; init; } = 20;
    public bool Hidden { get; init; }
    public bool IsCustom { get; init; }
    public bool Customized { get; init; }
    public long Position { get; init; }
    public string? Config { get; init; }

    /// <summary>APIv2ProfileSectionSetting.displayTitle.</summary>
    public string DisplayTitle => Title.Trim() is { Length: > 0 } title ? title
        : DefaultTitle.Trim() is { Length: > 0 } fallback ? fallback
        : string.Join(' ', SectionType.Split('_', StringSplitOptions.RemoveEmptyEntries)
            .Select(word => char.ToUpperInvariant(word[0]) + word[1..].ToLowerInvariant()));

    public string? UserCollectionId => SectionConfig.String(Config, "user_collection_id");
    public string? LibraryCollectionId => SectionConfig.String(Config, "library_collection_id");
}

/// <summary>
/// silo-apple APIv2SectionOverride (<c>SectionOverride</c> read, <c>SectionOverrideWrite</c> sent): one saved change of
/// the profile's layout. A null <see cref="Position"/> keeps the admin order; an empty <see cref="SectionId"/> is a
/// profile-built row. Configs are canonical JSON or null (omitted, never "{}").
/// </summary>
public sealed record SectionOverrideEntry(string Id, string SectionId, long? Position, bool Hidden)
{
    public bool Removed { get; init; }
    public string SectionType { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public bool? Featured { get; init; }
    public long? ItemLimit { get; init; }
    public bool IsUserAdded { get; init; }
    public string UserSectionType { get; init; } = string.Empty;
    public string UserTitle { get; init; } = string.Empty;
    public string? Config { get; init; }
    public string? UserConfig { get; init; }
}

/// <summary>
/// silo-apple ProfileHomeLayout.swift: the profile's own page layout as the server stores it, one override set per
/// profile and page, the same layout the web app's Home Screen settings and an admin's per-profile Home card edit.
/// Home renders <c>/api/v2/home/sections</c> in server order; nothing here is kept on the device.
/// </summary>
public static class ProfileHomeLayout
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
            && (isUserCollection ? row.UserCollectionId : row.LibraryCollectionId) == collectionId);

    /// <summary>A visible collection row showing <paramref name="collectionId"/>.</summary>
    public static ProfileSectionRow? PinnedCollectionRow(string collectionId, bool isUserCollection, IEnumerable<ProfileSectionRow> rows) =>
        MatchingCollectionRow(collectionId, isUserCollection, rows.Where(row => !row.Hidden));

    /// <summary>A new profile-owned collection row (ProfileHomeLayout.makeCollectionRow).</summary>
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
            Config = SectionConfig.Single(isUserCollection ? "user_collection_id" : "library_collection_id", collectionId),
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
