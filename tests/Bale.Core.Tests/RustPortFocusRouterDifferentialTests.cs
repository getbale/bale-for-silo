using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed <see cref="FocusRouter"/> against the C# original in
/// <c>Reference/FocusRouterReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortFocusRouterDifferentialTests
{
    private static readonly FocusInput[] AllInputs = Enum.GetValues<FocusInput>();
    private static readonly FocusZoneLayout[] AllLayouts = Enum.GetValues<FocusZoneLayout>();
    private static readonly FocusEntryRule[] AllEntryRules = Enum.GetValues<FocusEntryRule>();
    private static readonly FocusBackDestination[] AllBackDestinations = Enum.GetValues<FocusBackDestination>();

    [Fact]
    public void FocusRouterMatchesReferenceOnRandomMapsAndInputs()
    {
        var rng = new Random(20261206);
        var seenKinds = new HashSet<FocusRouteKind>();

        for (var m = 0; m < 400; m++)
        {
            var map = (m % 5) switch
            {
                0 => RandomLanding(rng),
                1 => RandomCalendar(rng),
                2 => RandomGrid(rng),
                3 => RandomDetailOrSearch(rng),
                _ => RandomArbitraryMap(rng),
            };

            var zoneIds = new List<string>(map.Zones.Select(z => z.Id)) { "unknown-zone" };
            if (map.Overlay is { } ov) zoneIds.Add(ov.Zone.Id);

            for (var step = 0; step < 30; step++)
            {
                FocusAddress? current = rng.Next(6) == 0
                    ? null
                    : map.MenuAnchorItem is { } anchor && rng.Next(8) == 0
                        ? new FocusAddress(FocusMap.TopBar, anchor)
                        : new FocusAddress(zoneIds[rng.Next(zoneIds.Count)], rng.Next(-2, 16));
                var input = AllInputs[rng.Next(AllInputs.Length)];

                var expected = ReferenceFocusRouter.Route(map, current, input);
                var actual = FocusRouter.Route(map, current, input);

                Assert.Equal(expected, actual);
                seenKinds.Add(actual.Kind);
            }
        }

        foreach (var kind in Enum.GetValues<FocusRouteKind>())
            Assert.Contains(kind, seenKinds);
    }

    private static FocusMap RandomLanding(Random rng)
    {
        var topBar = new FocusZone("bar", rng.Next(0, 6)) { Selected = OptIndex(rng, 6) };
        var rowCount = rng.Next(0, 5);
        var rows = new List<FocusZone>(rowCount);
        for (var i = 0; i < rowCount; i++)
        {
            var id = rng.Next(8) == 0 ? FocusMap.Synopsis : $"row-{i}";
            rows.Add(new FocusZone(id, rng.Next(0, 10), AllEntryRules[rng.Next(AllEntryRules.Length)])
            {
                Remembered = OptIndex(rng, 10),
                Selected = OptIndex(rng, 10),
                NamedItem = OptIndex(rng, 10),
            });
        }
        return AttachOptionalMapFields(rng, FocusMap.Landing(topBar, rows, home: rng.Next(2) == 0));
    }

    private static FocusMap RandomCalendar(Random rng)
    {
        var topBar = new FocusZone("bar", rng.Next(1, 5)) { Selected = OptIndex(rng, 5) };
        var header = new FocusZone("calendar-header", rng.Next(1, 4));
        var dates = new FocusZone(FocusMap.CalendarDates, rng.Next(1, 8), FocusEntryRule.Selected) { Selected = OptIndex(rng, 8) };
        var grid = new FocusZone("day-grid", rng.Next(0, 15), FocusEntryRule.Remembered, FocusZoneLayout.Grid, Columns: rng.Next(1, 7))
        {
            Remembered = OptIndex(rng, 15),
        };
        var retry = new FocusZone(FocusMap.CalendarStateActions, rng.Next(0, 3));
        return AttachOptionalMapFields(rng, FocusMap.Calendar(topBar, header, dates, grid, retry));
    }

    private static FocusMap RandomGrid(Random rng)
    {
        var headers = new List<FocusZone>();
        var headerCount = rng.Next(0, 3);
        for (var i = 0; i < headerCount; i++)
            headers.Add(new FocusZone($"hdr-{i}", rng.Next(0, 4), AllEntryRules[rng.Next(AllEntryRules.Length)]) { Selected = OptIndex(rng, 4) });

        var cardCount = rng.Next(0, 18);
        var columns = rng.Next(1, 7);
        int[]? rowStarts = cardCount > 0 && rng.Next(2) == 0 ? RandomRowStarts(rng, cardCount, columns) : null;
        var cards = new FocusZone("cards", cardCount, FocusEntryRule.Remembered, FocusZoneLayout.Grid, Columns: columns)
        {
            Remembered = OptIndex(rng, cardCount + 1),
            GridRowStarts = rowStarts,
        };
        FocusZone? stateActions = rng.Next(2) == 0 ? new FocusZone("state", rng.Next(0, 3)) : null;
        FocusZone? retry = rng.Next(2) == 0 ? new FocusZone("retry", rng.Next(0, 2)) : null;
        FocusZone? alphabet = rng.Next(2) == 0 ? new FocusZone("az", rng.Next(0, 8)) { Selected = OptIndex(rng, 8) } : null;
        return AttachOptionalMapFields(rng, FocusMap.Grid(headers, cards, stateActions, retry, alphabet, OptIndex(rng, cardCount + 1)));
    }

    private static FocusMap RandomDetailOrSearch(Random rng)
    {
        if (rng.Next(2) == 0)
        {
            var actions = new FocusZone("actions", rng.Next(1, 6)) { Remembered = OptIndex(rng, 6), NamedItem = OptIndex(rng, 6) };
            var sections = Enumerable.Range(0, rng.Next(0, 4))
                .Select(i => new FocusZone($"sec-{i}", rng.Next(0, 8), FocusEntryRule.Remembered) { Remembered = OptIndex(rng, 8) });
            FocusZone? seasons = rng.Next(2) == 0 ? new FocusZone("s", rng.Next(0, 5)) { Selected = OptIndex(rng, 5) } : null;
            FocusZone? episodes = rng.Next(2) == 0 ? new FocusZone("e", rng.Next(0, 10)) { Remembered = OptIndex(rng, 10) } : null;
            return AttachOptionalMapFields(rng, FocusMap.Detail(actions, sections, seasons, episodes, hasSynopsis: rng.Next(2) == 0));
        }
        var topBar = new FocusZone("bar", rng.Next(1, 5)) { Selected = OptIndex(rng, 5) };
        var field = new FocusZone("field", rng.Next(1, 3));
        var filters = new FocusZone("filters", rng.Next(0, 5)) { Selected = OptIndex(rng, 5) };
        var people = new FocusZone("people", rng.Next(0, 6)) { Remembered = OptIndex(rng, 6) };
        var results = new FocusZone("results", rng.Next(0, 16), Columns: rng.Next(1, 7)) { Remembered = OptIndex(rng, 16) };
        FocusZone? retry = rng.Next(2) == 0 ? new FocusZone("retry", rng.Next(0, 2)) : null;
        return AttachOptionalMapFields(rng, FocusMap.Search(topBar, field, filters, people, results, retry, OptIndex(rng, 20)));
    }

    private static FocusMap RandomArbitraryMap(Random rng)
    {
        var count = rng.Next(0, 6);
        var ids = new List<string>(count);
        for (var i = 0; i < count; i++)
            ids.Add(i == 0 && rng.Next(2) == 0 ? FocusMap.TopBar : $"z-{i}");

        var zones = new List<FocusZone>(count);
        for (var i = 0; i < count; i++)
        {
            var itemCount = rng.Next(0, 12);
            var layout = AllLayouts[rng.Next(AllLayouts.Length)];
            var cols = rng.Next(0, 5);
            var usePageEdges = layout == FocusZoneLayout.Grid && rng.Next(2) == 0;
            int[]? rowStarts = usePageEdges && itemCount > 0 && rng.Next(2) == 0
                ? RandomRowStarts(rng, itemCount, Math.Max(1, cols))
                : null;
            zones.Add(new FocusZone(ids[i], itemCount, AllEntryRules[rng.Next(AllEntryRules.Length)], layout, cols)
            {
                UseGridPageEdges = usePageEdges,
                GridRowStarts = rowStarts,
                Remembered = OptIndex(rng, itemCount + 2),
                Selected = OptIndex(rng, itemCount + 2),
                NamedItem = OptIndex(rng, itemCount + 2),
                Left = RandomEdge(rng, ids),
                Right = RandomEdge(rng, ids),
                Up = RandomEdge(rng, ids),
                Down = RandomEdge(rng, ids),
            });
        }
        var map = new FocusMap(zones, AllBackDestinations[rng.Next(AllBackDestinations.Length)]);
        return AttachOptionalMapFields(rng, map);
    }

    private static FocusMap AttachOptionalMapFields(Random rng, FocusMap map)
    {
        var ids = map.Zones.Select(z => z.Id).ToList();
        string? PickId() => ids.Count > 0 && rng.Next(3) == 0 ? ids[rng.Next(ids.Count)] : null;

        FocusOverlay? overlay = null;
        if (rng.Next(3) == 0)
        {
            var ovZone = new FocusZone("overlay", rng.Next(0, 6), AllEntryRules[rng.Next(AllEntryRules.Length)],
                AllLayouts[rng.Next(AllLayouts.Length)], rng.Next(1, 4))
            {
                Remembered = OptIndex(rng, 6),
                Selected = OptIndex(rng, 6),
                NamedItem = OptIndex(rng, 6),
                Left = rng.Next(3) == 0 ? FocusEdge.Named("edge-left") : default,
                Right = rng.Next(3) == 0 ? FocusEdge.Named("edge-right") : default,
                Up = rng.Next(3) == 0 ? FocusEdge.Named("edge-up") : default,
                Down = rng.Next(3) == 0 ? FocusEdge.Named("edge-down") : default,
            };
            var returnToId = PickId();
            overlay = new FocusOverlay(ovZone, CapturesDirections: rng.Next(3) != 0)
            {
                ReturnTo = returnToId is not null ? new FocusAddress(returnToId, rng.Next(-1, 10)) : null,
            };
        }

        var remId = PickId();
        return map with
        {
            DefaultContentZone = map.DefaultContentZone ?? PickId(),
            RememberedContent = remId is not null ? new FocusAddress(remId, rng.Next(-1, 10)) : null,
            Overlay = overlay,
            MenuAnchorItem = rng.Next(3) == 0 ? rng.Next(0, 5) : null,
            BackZone = map.BackZone ?? PickId(),
        };
    }

    private static FocusEdge RandomEdge(Random rng, List<string> ids) => rng.Next(4) switch
    {
        1 => FocusEdge.NextZone,
        2 when ids.Count > 0 => FocusEdge.Named(ids[rng.Next(ids.Count)], OptIndex(rng, 10)),
        3 => FocusEdge.Named("missing-zone"),
        _ => default,
    };

    private static int[] RandomRowStarts(Random rng, int count, int maxCols)
    {
        var starts = new List<int> { 0 };
        var pos = 0;
        while (pos < count)
        {
            var step = rng.Next(1, Math.Max(2, maxCols + 1));
            pos += step;
            if (pos < count) starts.Add(pos);
        }
        return [.. starts];
    }

    private static int? OptIndex(Random rng, int max) => rng.Next(3) == 0 ? null : rng.Next(-1, max);
}
