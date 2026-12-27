namespace Bale.Core.Browse;

/// <summary>
/// Search's focus memory (RT-1…RT-4): identities written as focus moves, resolved against whatever the page shows on
/// return. A result is kept by content id, a person by person id; the index is only a hint for an item that is gone.
/// </summary>
public sealed class SearchFocus
{
    // The page's zones, from the top.
    public const string Field = "search-field";
    public const string Filters = "search-filters";
    public const string People = "search-people";
    public const string Results = "search-results";
    public const string Retry = "search-retry";

    public string? FocusedZone { get; private set; }
    public string? ResultId { get; private set; }
    public int ResultIndex { get; private set; }
    public string? PersonId { get; private set; }
    public int PersonIndex { get; private set; }

    /// <summary>The zone whose item the viewer opened last (results → Detail, people → person page).</summary>
    public string? Opened { get; private set; }

    /// <summary>
    /// RT-5: from a person page → that person. Decided by what was opened, not by the last focus: while the page
    /// leaves, focus can fall onto a portrait (seen on the console) and must not change the return target.
    /// </summary>
    public bool ReturnsToPerson => Opened == People;

    /// <summary>RT-3: from Detail → the result that opened it.</summary>
    public bool ReturnsToResult => Opened == Results;

    /// <summary>The viewer opened the focused item of <paramref name="zone"/>.</summary>
    public void NoteOpened(string zone) => Opened = zone;

    public void RememberResult(string contentId, int index)
    {
        FocusedZone = Results;
        ResultId = contentId;
        ResultIndex = Math.Max(0, index);
    }

    public void RememberPerson(string personId, int index)
    {
        FocusedZone = People;
        PersonId = personId;
        PersonIndex = Math.Max(0, index);
    }

    /// <summary>A header control took focus; the zone is noted, the remembered items stay.</summary>
    public void NoteZone(string zone) => FocusedZone = zone;

    /// <summary>A new query or filter: the old identities mean nothing in the new results.</summary>
    public void Reset()
    {
        FocusedZone = null;
        Opened = null;
        ResultId = null;
        ResultIndex = 0;
        PersonId = null;
        PersonIndex = 0;
    }

    /// <summary>RT-3/RT-4: the remembered result where it is now, else its neighbour at the old index; null without either.</summary>
    public int? ResolveResult(GridCards? results) =>
        ResultId is not null && results?.ReturnIndex(ResultId, ResultIndex) is >= 0 and var index ? index : null;

    /// <summary>The remembered person, or null: a person is never replaced by a neighbour (Up then takes the filter).</summary>
    public int? ResolvePerson(IReadOnlyList<string> personIds) =>
        PersonId is null ? null : IndexOf(personIds, PersonId) is var index && index >= 0 ? index : null;

    /// <summary>
    /// PM-Search-1/ST-2 after a response: a failed search focuses Retry, except while the viewer is in the field
    /// (typing must never lose focus). Empty or successful results never move focus.
    /// </summary>
    public static bool FocusRetryAfterFailure(string? focusedZone) => focusedZone != Field;

    private static int IndexOf(IReadOnlyList<string> ids, string id)
    {
        for (var index = 0; index < ids.Count; index++)
            if (string.Equals(ids[index], id, StringComparison.Ordinal)) return index;
        return -1;
    }
}
