using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Settings.HomeSections;

/// <summary>
/// The Customize Home page's model (ui-pages.md B.2 item 8, Home sections; silo-apple HomeSectionsEditorModel.swift and
/// tvOS TVHomeCustomizeOverlay.swift). It edits the profile's full row list in memory: hidden rows keep their slots in
/// that list (so moving visible rows never perturbs the admin order around them) and are shown in their own group.
/// Bale saves once, when the page is left (Back or Done), with <see cref="Overrides"/>. The edits themselves are in
/// native/bale-core (home_sections/editor.rs); this object keeps the rows.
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
        return Edit(id, "move", writer => writer.WriteNumber("offset", offset));
    }

    /// <summary>HomeSectionsEditorModel.moveToTop: a hidden row is shown and put first.</summary>
    public bool MoveToTop(string id) => Edit(id, "move_to_top");

    /// <summary>HomeSectionsEditorModel.moveToBottom: to the end of the visible slots, hidden rows stay put.</summary>
    public bool MoveToBottom(string id) => Edit(id, "move_to_bottom");

    public bool SetHidden(string id, bool hidden) => Edit(id, "set_hidden", writer => writer.WriteBoolean("hidden", hidden));

    /// <summary>Delete row: only rows the profile added (Yours).</summary>
    public bool RemoveCustom(string id) => Edit(id, "remove_custom");

    /// <summary>
    /// HomeSectionsEditorModel.addRecipeRow: a hidden row of the same recipe, config and title is shown again; otherwise
    /// a new Yours row goes to the end. Returns the id of the row that now shows it, or null when nothing changed.
    /// </summary>
    public string? AddRecipe(string sectionType, string title, string? config) =>
        Add(BaleCoreHomeSections.AddRecipe(Rows, title, sectionType, config), sectionType, title);

    /// <summary>HomeSectionsEditorModel.addCollectionRow, with the same reuse of a matching hidden row.</summary>
    public string? AddCollection(string collectionId, string title, bool isUserCollection) =>
        Add(BaleCoreHomeSections.AddCollection(Rows, title, collectionId, isUserCollection), "collection", title);

    /// <summary>A visible row already shows this recipe (the picker marks it added).</summary>
    public bool IsRecipePresent(string sectionType, string? config)
    {
        config = SectionConfig.Canonical(config);
        ProfileSectionRow.LoadFacts(Rows);
        return Rows.Any(row => !row.Hidden && MatchesRecipe(row, sectionType, config));
    }

    public bool IsCollectionPresent(string collectionId, bool isUserCollection)
    {
        ProfileSectionRow.LoadFacts(Rows);
        return ProfileHomeLayout.PinnedCollectionRow(collectionId, isUserCollection, Rows) is not null;
    }

    /// <summary>HomeSectionsEditorModel.matchesRecipe: same type (any case) and the same normalized config.</summary>
    public static bool MatchesRecipe(ProfileSectionRow row, string sectionType, string? canonicalConfig) =>
        string.Equals(row.SectionType, sectionType, StringComparison.OrdinalIgnoreCase)
        && string.Equals(row.CanonicalConfig, canonicalConfig, StringComparison.Ordinal);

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

    private bool Edit(string id, string kind, Action<Utf8JsonWriter>? argument = null) =>
        Apply(BaleCoreHomeSections.Edit(Rows, id, kind, argument));

    private string? Add(RowAddition addition, string sectionType, string title)
    {
        if (addition is { Kind: "show", Row: { } index }) return SetHidden(Rows[index].Id, false) ? Rows[index].Id : null;
        if (addition.Kind != "append") return null;
        var id = _newId();
        Apply(Rows.Append(new ProfileSectionRow(id, sectionType, title)
        {
            DefaultTitle = title,
            IsCustom = true,
            Customized = true,
            Position = addition.Position,
            Config = addition.Config,
        }).ToList());
        return id;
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
