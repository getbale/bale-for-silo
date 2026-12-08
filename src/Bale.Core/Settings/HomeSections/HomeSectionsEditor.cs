namespace Bale.Core.Settings.HomeSections;

/// <summary>
/// The Customize Home page's model (ui-pages.md B.2 item 8, Home sections; silo-apple HomeSectionsEditorModel.swift and
/// tvOS TVHomeCustomizeOverlay.swift). It edits the profile's full row list in memory: hidden rows keep their slots in
/// that list (so moving visible rows never perturbs the admin order around them) and are shown in their own group.
/// Bale saves once, when the page is left (Back or Done), with <see cref="Overrides"/>.
/// </summary>
public sealed class HomeSectionsEditor
{
    private readonly Func<string> _newId;

    public HomeSectionsEditor(IReadOnlyList<ProfileSectionRow> rows, IReadOnlyList<SectionOverrideEntry> saved, Func<string>? newId = null)
    {
        _newId = newId ?? ProfileHomeLayout.NewId;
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

    /// <summary>The override set that saves the current rows (ProfileHomeLayout's rule).</summary>
    public IReadOnlyList<SectionOverrideEntry> Overrides() => ProfileHomeLayout.Overrides(Rows, Baseline, Saved, _newId);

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
        config = SectionConfig.Canonical(config);
        var hidden = Rows.FirstOrDefault(row => row.Hidden && MatchesRecipe(row, sectionType, config)
            && string.Equals(row.DisplayTitle, title, StringComparison.OrdinalIgnoreCase) && row.ItemLimit == 20 && !row.Featured);
        if (hidden is not null) return SetHidden(hidden.Id, false) ? hidden.Id : null;
        var id = _newId();
        Apply(Rows.Append(new ProfileSectionRow(id, sectionType, title)
        {
            DefaultTitle = title,
            IsCustom = true,
            Customized = true,
            Position = ProfileHomeLayout.NextAppendPosition(Rows),
            Config = config,
        }).ToList());
        return id;
    }

    /// <summary>HomeSectionsEditorModel.addCollectionRow, with the same reuse of a matching hidden row.</summary>
    public string? AddCollection(string collectionId, string title, bool isUserCollection)
    {
        var hidden = Rows.Where(row => row.Hidden).FirstOrDefault(row =>
            ProfileHomeLayout.MatchingCollectionRow(collectionId, isUserCollection, [row]) is not null
            && string.Equals(row.DisplayTitle, title, StringComparison.OrdinalIgnoreCase) && row.ItemLimit == 20 && !row.Featured);
        if (hidden is not null) return SetHidden(hidden.Id, false) ? hidden.Id : null;
        var id = _newId();
        Apply(Rows.Append(ProfileHomeLayout.MakeCollectionRow(id, title, collectionId, isUserCollection,
            ProfileHomeLayout.NextAppendPosition(Rows))).ToList());
        return id;
    }

    /// <summary>A visible row already shows this recipe (the picker marks it added).</summary>
    public bool IsRecipePresent(string sectionType, string? config)
    {
        config = SectionConfig.Canonical(config);
        return Rows.Any(row => !row.Hidden && MatchesRecipe(row, sectionType, config));
    }

    public bool IsCollectionPresent(string collectionId, bool isUserCollection) =>
        ProfileHomeLayout.PinnedCollectionRow(collectionId, isUserCollection, Rows) is not null;

    /// <summary>HomeSectionsEditorModel.matchesRecipe: same type (any case) and the same normalized config.</summary>
    public static bool MatchesRecipe(ProfileSectionRow row, string sectionType, string? canonicalConfig) =>
        string.Equals(row.SectionType, sectionType, StringComparison.OrdinalIgnoreCase)
        && string.Equals(SectionConfig.Canonical(row.Config), canonicalConfig, StringComparison.Ordinal);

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
