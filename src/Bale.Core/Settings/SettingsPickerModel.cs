namespace Bale.Core.Settings;

/// <summary>One option of a choice panel: its id, which is what is stored, and its label.</summary>
public sealed record SettingsChoice(string Id, string Label);

/// <summary>A choice panel: its title, its options in order and the checked one's id (null when none is).</summary>
public sealed record SettingsPickerModel(string Title, IReadOnlyList<SettingsChoice> Options, string? SelectedId);
