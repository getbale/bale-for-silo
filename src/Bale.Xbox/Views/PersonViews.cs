using System.ComponentModel;
using Bale.Core.People;
using Bale.Core.Text;

namespace Bale.Xbox.Views;

public sealed partial class PersonBadgeView(string text)
{
    public string Text => text;
}

public sealed partial class PersonFilterView(PersonMediaFilter filter, bool selected) : INotifyPropertyChanged
{
    private long? _count;

    public PersonMediaFilter Filter => filter;
    public string Label => _count is { } count ? $"{filter.Label} {CountFormat.Grouped(count)}" : filter.Label;
    public bool Selected => selected;
    public event PropertyChangedEventHandler? PropertyChanged;

    internal void ShowCount(long? count)
    {
        if (count == _count) return;
        _count = count;
        PropertyChanged?.Invoke(this, new(nameof(Label)));
    }
}

/// <summary>
/// Per-stack-entry state, not a per-page-type navigation cache: Person → Detail → another Person
/// must not overwrite the first person's filmography or return target (TvPersonDetailScreen.kt).
/// </summary>
internal sealed class PersonPageEntry(string personId)
{
    public string PersonId { get; } = personId;
    public PersonProfile? Profile { get; set; }
    public PersonWorks Works { get; } = new();
    public IReadOnlyList<PersonMediaFilter> Filters { get; set; } = (PersonMediaFilter[])[PersonMediaFilter.All, PersonMediaFilter.Movies, PersonMediaFilter.Series];
    public Dictionary<PersonMediaFilter, long> KnownWorkCounts { get; } = new();
    public bool FiltersLoaded { get; set; }
    public bool ShowAudiobooks { get; set; } = true;
    public string? ReturnItemId { get; set; }
    public int ReturnItemIndex { get; set; }
}
