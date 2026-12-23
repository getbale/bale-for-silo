using Bale.Core.Browse;
using Bale.Core.People;

namespace Bale.Xbox.Views;

/// <summary>
/// Per-stack-entry state, not a per-page-type navigation cache: Person → Detail → another Person
/// must not overwrite the first person's filmography or return target (TvPersonDetailScreen.kt).
/// </summary>
internal sealed class PersonPageEntry(string personId)
{
    public string PersonId { get; } = personId;
    public PersonFacts? Profile { get; set; }
    public PersonWorks Works { get; } = new();
    public IReadOnlyList<PersonMediaFilter> Filters { get; set; } = (PersonMediaFilter[])[PersonMediaFilter.All, PersonMediaFilter.Movies, PersonMediaFilter.Series];
    public Dictionary<PersonMediaFilter, long> KnownWorkCounts { get; } = new();
    public bool FiltersLoaded { get; set; }
    /// <summary>For the next filter's works; those on screen keep what they were asked for with.</summary>
    public bool ShowAudiobooks { get; set; } = true;
    public string? ReturnItemId { get; set; }
    public int ReturnItemIndex { get; set; }
}
