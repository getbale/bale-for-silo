using Bale.Core.Native;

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

    private RowFactsCache _facts;

    /// <summary>APIv2ProfileSectionSetting.displayTitle.</summary>
    public string DisplayTitle => Facts.DisplayTitle;

    public string? UserCollectionId => BaleCoreHomeSections.Read(Facts.UserCollectionId, Config);
    public string? LibraryCollectionId => BaleCoreHomeSections.Read(Facts.LibraryCollectionId, Config);

    /// <summary><see cref="SectionConfig.Canonical"/> of <see cref="Config"/>.</summary>
    internal string? CanonicalConfig => BaleCoreHomeSections.Read(Facts.Config, Config);

    internal bool IsCollection => Facts.IsCollection;

    private RowFacts Facts
    {
        get
        {
            if (_facts.For(this) is { } known) return known;
            LoadFacts([this]);
            return _facts.For(this)!;
        }
    }

    /// <summary>
    /// Works out in one call what the properties above say of every row that doesn't know it yet; they are read again
    /// and again while the page draws.
    /// </summary>
    internal static void LoadFacts(IReadOnlyList<ProfileSectionRow> rows)
    {
        var missing = rows.Where(row => row._facts.For(row) is null).ToArray();
        if (missing.Length == 0) return;
        var facts = BaleCoreHomeSections.Facts(missing);
        for (var index = 0; index < missing.Length; index++) missing[index]._facts.Set(missing[index], facts[index]);
    }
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
/// Home renders <c>/api/v2/home/sections</c> in server order; nothing here is kept on the device. The rules are in
/// native/bale-core (home_sections/overrides.rs).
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
        IReadOnlyList<ProfileSectionRow> baseline, IReadOnlyList<SectionOverrideEntry> saved, Func<string>? newId = null) =>
        BaleCoreHomeSections.Overrides(rows, baseline, saved, newId ?? NewId);

    /// <summary>One past the highest position on the page (web <c>nextAppendPosition</c>); admin positions can be sparse.</summary>
    public static long NextAppendPosition(IReadOnlyList<ProfileSectionRow> rows) =>
        BaleCoreHomeSections.NextAppendPosition(rows);

    /// <summary>Any collection row (even hidden) showing <paramref name="collectionId"/>.</summary>
    public static ProfileSectionRow? MatchingCollectionRow(string collectionId, bool isUserCollection, IEnumerable<ProfileSectionRow> rows) =>
        rows.FirstOrDefault(row => row.IsCollection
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
}
