namespace Bale.Core.Browse;

public enum FocusZoneLayout { Horizontal, Vertical, Grid }
public enum FocusEntryRule { Remembered, Selected, First, Named }
public enum FocusEdgeKind { Stop, NextZone, Named }
public enum FocusBackDestination { Pop, Home, Exit }

public readonly record struct FocusEdge(FocusEdgeKind Kind, string? ZoneId = null, int? Item = null)
{
    public static FocusEdge NextZone => new(FocusEdgeKind.NextZone);
    public static FocusEdge Named(string zoneId, int? item = null) => new(FocusEdgeKind.Named, zoneId, item);
}

public readonly record struct FocusAddress(string ZoneId, int Item);

/// <summary>Focusable items in their logical order. Indices refer to this snapshot of the zone.</summary>
public sealed record FocusZone(string Id, int Count, FocusEntryRule EntryRule = FocusEntryRule.First,
    FocusZoneLayout Layout = FocusZoneLayout.Horizontal, int Columns = 1)
{
    // Sectioned grids supply the first card index of each row. Blank slots have no focus index.
    public int[]? GridRowStarts { get; init; }
    internal bool UseGridPageEdges { get; init; }

    public int? Remembered { get; init; }
    public int? Selected { get; init; }
    public int? NamedItem { get; init; }

    public FocusEdge Left { get; init; }
    public FocusEdge Right { get; init; }
    public FocusEdge Up { get; init; }
    public FocusEdge Down { get; init; }

    internal FocusZone WithVerticalNeighbors() => this with { Up = FocusEdge.NextZone, Down = FocusEdge.NextZone };
}

/// <param name="CapturesDirections">A dwell preview is open for Back, but directions still belong to its anchor tab until it is entered.</param>
public sealed record FocusOverlay(FocusZone Zone, bool CapturesDirections = true)
{
    public FocusAddress? ReturnTo { get; init; }
}

/// <summary>Ordered zones for one page. The view supplies current selection, memory and the topmost overlay.</summary>
public sealed record FocusMap(IReadOnlyList<FocusZone> Zones, FocusBackDestination Back)
{
    public const string TopBar = "top-bar";
    public const string CalendarDates = "calendar-dates";
    public const string CalendarStateActions = "calendar-state-actions";
    public const string GridAlphabet = "alphabet";
    public const string Synopsis = "synopsis";
    public const string Actions = "actions";
    public const string Seasons = "seasons";
    public const string Episodes = "episodes";
    public const string SearchField = "search-field";
    public const string SearchFilters = "search-filters";
    public const string SearchPeople = "search-people";
    public const string SearchResults = "search-results";
    public const string SearchRetry = "search-retry";

    public string? DefaultContentZone { get; init; }
    public FocusAddress? RememberedContent { get; init; }
    public FocusOverlay? Overlay { get; init; }
    public int? MenuAnchorItem { get; init; }

    /// <summary>BK-4: Back from any other content zone first returns here; Back from this zone leaves the page.</summary>
    public string? BackZone { get; init; }

    /// <summary>
    /// A landing's info box is not focusable (ui-spec B.1, behavior-spec PM-*): a synopsis zone never joins the landing's order, so
    /// Up from the first row reaches the top bar. Only Detail's synopsis is a zone.
    /// </summary>
    public static FocusMap Landing(FocusZone topBar, IEnumerable<FocusZone> rows, bool home) =>
        new([topBar with { Id = TopBar, EntryRule = FocusEntryRule.Selected, Down = FocusEdge.NextZone },
            .. rows.Where(zone => zone.Id != Synopsis).Select(zone => zone.WithVerticalNeighbors())],
            home ? FocusBackDestination.Exit : FocusBackDestination.Home);

    public static FocusMap Calendar(FocusZone topBar, FocusZone header, FocusZone dates, FocusZone grid, FocusZone retry)
    {
        var below = grid.Count > 0 ? FocusEdge.Named(grid.Id, item: 0) : FocusEdge.Named(retry.Id);
        return new([
            topBar with { Id = TopBar, EntryRule = FocusEntryRule.Selected },
            header with { Up = FocusEdge.Named(TopBar), Down = FocusEdge.Named(dates.Id) },
            dates with { Up = FocusEdge.Named(header.Id, item: 0), Down = below },
            grid with { Up = FocusEdge.Named(dates.Id), UseGridPageEdges = true },
            retry with { Up = FocusEdge.Named(dates.Id) },
        ], FocusBackDestination.Home) { DefaultContentZone = dates.Id };
    }

    public static FocusMap Grid(IEnumerable<FocusZone> headers, FocusZone cards, FocusZone? stateActions = null,
        FocusZone? retryFooter = null, FocusZone? alphabet = null, int? alphabetReturn = null)
    {
        var zones = headers.Where(zone => zone.Count > 0).ToList();
        zones.Add(cards with
        {
            Layout = FocusZoneLayout.Grid,
            UseGridPageEdges = true,
            EntryRule = FocusEntryRule.Remembered,
            Right = alphabet is { Count: > 0 } ? FocusEdge.Named(GridAlphabet) : default,
        });
        if (stateActions is { Count: > 0 })
            zones.Add(stateActions with { Right = alphabet is { Count: > 0 } && cards.Count == 0
                ? FocusEdge.Named(GridAlphabet) : default });
        if (retryFooter is { Count: > 0 }) zones.Add(retryFooter);

        // The alphabet is beside the grid, outside the vertical order.
        for (var index = 0; index < zones.Count; index++)
            zones[index] = zones[index] with
            {
                Up = zones[index].Up != default ? zones[index].Up : index > 0 ? FocusEdge.NextZone : default,
                Down = zones.Skip(index + 1).Any(zone => zone.Count > 0) ? FocusEdge.NextZone : default,
            };

        if (alphabet is { Count: > 0 })
        {
            var left = cards.Count > 0 ? FocusEdge.Named(cards.Id, alphabetReturn)
                : stateActions is { Count: > 0 } ? FocusEdge.Named(stateActions.Id)
                : zones.FirstOrDefault(zone => zone.Count > 0) is { } header ? FocusEdge.Named(header.Id) : default;
            zones.Add(alphabet with { Id = GridAlphabet, EntryRule = FocusEntryRule.Selected,
                Layout = FocusZoneLayout.Vertical, Left = left });
        }
        return new(zones, FocusBackDestination.Pop);
    }

    public static FocusMap Detail(FocusZone actions, IEnumerable<FocusZone> sections,
        FocusZone? seasons = null, FocusZone? episodes = null, bool hasSynopsis = false)
    {
        var zones = new List<FocusZone>();
        if (hasSynopsis) zones.Add(new(Synopsis, 1) { Down = FocusEdge.NextZone });
        zones.Add((actions with { Id = Actions, EntryRule = FocusEntryRule.Remembered }).WithVerticalNeighbors()
            with { Up = hasSynopsis ? FocusEdge.NextZone : default });
        if (seasons is not null)
            zones.Add((seasons with { Id = Seasons, EntryRule = FocusEntryRule.Selected }).WithVerticalNeighbors());
        if (episodes is not null)
            zones.Add((episodes with { Id = Episodes, EntryRule = FocusEntryRule.Remembered }).WithVerticalNeighbors());
        zones.AddRange(sections.Select(zone => zone.WithVerticalNeighbors()));
        return new(zones, FocusBackDestination.Pop) { DefaultContentZone = Actions };
    }

    /// <summary>
    /// PM-Search-1: top bar → field (query box, then Clear) → filters [selected] → People rail [remembered] → results
    /// grid [remembered] → Retry. Up from the first result row reaches the People rail, else the selected filter.
    /// <paramref name="resultBelowPerson"/> is the first-row card beneath the focused portrait (Down from People).
    /// BK-4: Back from below the field returns to it; the next Back leaves Search for Home.
    /// </summary>
    public static FocusMap Search(FocusZone topBar, FocusZone field, FocusZone filters, FocusZone people,
        FocusZone results, FocusZone? retry = null, int? resultBelowPerson = null)
    {
        var hasRetry = retry is { Count: > 0 };
        var peopleDown = resultBelowPerson is { } below && results.Count > 0
            ? FocusEdge.Named(SearchResults, Math.Clamp(below, 0, results.Count - 1)) : FocusEdge.NextZone;
        List<FocusZone> zones =
        [
            topBar with { Id = TopBar, EntryRule = FocusEntryRule.Selected, Down = FocusEdge.NextZone },
            (field with { Id = SearchField, EntryRule = FocusEntryRule.First, Layout = FocusZoneLayout.Horizontal })
                .WithVerticalNeighbors(),
            (filters with { Id = SearchFilters, EntryRule = FocusEntryRule.Selected }).WithVerticalNeighbors(),
            (people with { Id = SearchPeople, EntryRule = FocusEntryRule.Remembered }).WithVerticalNeighbors()
                with { Down = peopleDown },
            results with
            {
                Id = SearchResults,
                Layout = FocusZoneLayout.Grid,
                UseGridPageEdges = true,
                EntryRule = FocusEntryRule.Remembered,
                Up = FocusEdge.NextZone,
                Down = hasRetry ? FocusEdge.NextZone : default,
            },
        ];
        if (hasRetry)
            zones.Add(retry! with { Id = SearchRetry, EntryRule = FocusEntryRule.First, Up = FocusEdge.NextZone, Down = default });
        return new(zones, FocusBackDestination.Home) { DefaultContentZone = SearchField, BackZone = SearchField };
    }
}
