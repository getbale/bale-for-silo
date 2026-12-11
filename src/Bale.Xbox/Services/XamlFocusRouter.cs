#if DEBUG_SERVER
using System.Text;
#endif
using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>Connects the Core map to XAML focus. Rails and page entry/return retain their scroll ownership.</summary>
internal static class XamlFocusRouter
{
    private static int _inputGeneration;

#if DEBUG_SERVER
    private static WeakReference<FocusMemory>? _homeMemory;
    private static WeakReference<Bale.Core.SiloClient>? _homeClient;
    private static string? _homeProfile;

    /// <summary>The Home entry bale-debug.sh focus-memory reads.</summary>
    internal static void TrackHome(FocusMemory memory)
    {
        _homeMemory = new(memory);
        _homeClient = Session.Client is { } client ? new(client) : null;
        _homeProfile = Session.Client?.ProfileId;
    }

    internal static string DescribeMemory()
    {
        if (_homeMemory?.TryGetTarget(out var memory) != true || memory is null
            || _homeClient?.TryGetTarget(out var client) != true || client is null
            || !ReferenceEquals(client, Session.Client) || client.ProfileId != _homeProfile)
            return "focus-memory: no Home entry\n";

        return DescribeMemory("Home", memory);
    }

    internal static string DescribeMemory(string page, FocusMemory memory, string? focusedZone = null)
    {
        var output = new StringBuilder();
        var zoneId = focusedZone ?? memory.FocusedZone;
        output.AppendLine($"{page} focused-zone={(zoneId is not null ? DebugNavigationHistory.Identity(zoneId) : "-")} input={(memory.HasInput ? "yes" : "no")}");
        foreach (var (zone, item) in memory.Zones)
        {
            var itemId = item.ItemId == BrowseFocus.ExploreAllKey ? "<explore-all>" : DebugNavigationHistory.Identity(item.ItemId);
            output.AppendLine($"  zone={DebugNavigationHistory.Identity(zone)} item={itemId} index={item.IndexHint} slot={item.SlotHint}");
        }
        return output.ToString();
    }
#endif

    internal static bool Applies(Frame frame) =>
        frame.Content is DetailPage or CatalogGridPage or PersonPage
#if DEBUG_SERVER
        or RustGridPage
#endif
        || frame.Content is ShellPage { RoutesLandingFocus: true } or ShellPage { RoutesGridFocus: true };

    internal static bool TryDirection(Frame frame, KeyRoutedEventArgs e)
    {
        if (MediaGrid.Direction(e.Key) is not { } direction || !Applies(frame)) return false;
        var input = direction switch
        {
            GridDirection.Left => FocusInput.Left,
            GridDirection.Right => FocusInput.Right,
            GridDirection.Up => FocusInput.Up,
            _ => FocusInput.Down,
        };
        try
        {
            return Route(frame, e.OriginalSource as DependencyObject, input, e.KeyStatus.WasKeyDown) is not null;
        }
        catch (Exception error)
        {
            Log.Error("Focus router", error);
            return true;
        }
    }

    internal static FocusRouteKind? TryBack(Frame frame)
    {
        if (!Applies(frame)) return null;
        if (frame.Content is ShellPage shell) shell.NoteLandingFocusInput();
        try
        {
            return Route(frame, FocusManager.GetFocusedElement() as DependencyObject, FocusInput.Back, repeat: false)?.Kind;
        }
        catch (Exception error)
        {
            Log.Error("Focus router Back", error);
            return FocusRouteKind.Stop;
        }
    }

    private static FocusRoute? Route(Frame frame, DependencyObject? source, FocusInput input, bool repeat)
    {
        var request = new Input(input, repeat, ++_inputGeneration);
        return frame.Content switch
        {
            DetailPage detail => detail.RouteFocus(source, request),
            CatalogGridPage catalog => catalog.RouteGridFocus(source, request),
#if DEBUG_SERVER
            RustGridPage rust => rust.RouteFocus(source, request),
#endif
            PersonPage person => person.RouteGridFocus(source, request),
            ShellPage { RoutesGridFocus: true } shell => shell.RouteGridFocus(source, request),
            ShellPage shell => shell.RouteLandingFocus(source, request),
            _ => null,
        };
    }

    internal readonly record struct Input(FocusInput Key, bool Repeat, int Generation)
    {
        internal bool StillCurrent => Generation == _inputGeneration;
        internal bool Horizontal => Key is FocusInput.Left or FocusInput.Right;
    }

    internal sealed record Binding(FocusZone Zone, Func<DependencyObject?, int?> Locate, Action<int, bool, Input> Move)
    {
        internal FocusAddress? Address(DependencyObject? source) =>
            Locate(source) is { } index ? new FocusAddress(Zone.Id, index) : null;
    }

    internal static Binding Controls(string id, IEnumerable<Control> candidates, Control? remembered = null,
        Control? selected = null, Control? named = null, FocusZoneLayout layout = FocusZoneLayout.Horizontal,
        Action<Control>? focus = null) =>
        Focusable(id, candidates.Where(IsFocusable).ToArray(), remembered, selected, named, layout, focus);

    // Collection expressions bind here: CsWinRT rejects them for read-only interface types (CsWinRT1032).
    internal static Binding Controls(string id, ReadOnlySpan<Control> candidates, Control? remembered = null,
        Control? selected = null, Control? named = null, FocusZoneLayout layout = FocusZoneLayout.Horizontal,
        Action<Control>? focus = null)
    {
        List<Control> controls = [];
        foreach (var control in candidates)
            if (IsFocusable(control)) controls.Add(control);
        return Focusable(id, [.. controls], remembered, selected, named, layout, focus);
    }

    private static Binding Focusable(string id, Control[] controls, Control? remembered, Control? selected,
        Control? named, FocusZoneLayout layout, Action<Control>? focus)
    {
        var zone = new FocusZone(id, controls.Length, Layout: layout)
        {
            Remembered = Index(Array.IndexOf(controls, remembered)),
            Selected = Index(Array.IndexOf(controls, selected)),
            NamedItem = Index(Array.IndexOf(controls, named)),
        };
        return new Binding(zone, source => Index(Array.FindIndex(controls, control => Within(source, control))),
            (index, _, _) =>
            {
                if (focus is null) controls[index].Focus(FocusState.Keyboard);
                else focus(controls[index]);
            });
    }

    internal static bool IsFocusable(Control control) =>
        control is { Visibility: Visibility.Visible, IsEnabled: true, IsTabStop: true };

    internal static Binding RailZone(string id, Rail rail, object? selected = null, object? named = null)
    {
        var items = rail.List.Items;
        var zone = new FocusZone(id, items.Count, FocusEntryRule.Remembered)
        {
            Remembered = ItemIndex(rail, rail.Remembered),
            Selected = ItemIndex(rail, selected),
            NamedItem = ItemIndex(rail, named),
        };
        return new Binding(zone, source => ItemIndex(rail, rail.ItemAtSource(source)),
            (index, sameZone, input) => FocusRail(rail, index, sameZone, input));
    }

    internal static Binding RailZone(string id, RailView rail, object? named = null, int first = 0, int? count = null)
    {
        var size = count ?? rail.Count;
        int? Local(int? index) => index is { } item && item >= first && item - first < size ? item - first : null;
        var zone = new FocusZone(id, size, FocusEntryRule.Remembered)
        {
            Remembered = Local(rail.IndexOf(rail.Remembered)),
            NamedItem = Local(rail.IndexOf(named)),
        };
        return new Binding(zone, source => Local(rail.IndexAtSource(source)),
            (index, sameZone, input) => rail.RouteTo(index + first,
                sameZone && input.Horizontal ? input.Key == FocusInput.Left ? -1 : 1 : 0, input.Repeat));
    }

    internal static Binding GridZone(string id, MediaGrid grid, int? remembered) =>
        new(new FocusZone(id, grid.Count, FocusEntryRule.Remembered, FocusZoneLayout.Grid, grid.Columns)
            {
                Remembered = remembered,
                GridRowStarts = grid.SectionRowStarts,
            },
            grid.IndexAtSource, (index, _, input) => grid.FocusAt(index, () => input.StillCurrent));

    internal static FocusRoute? ApplyGrid(FocusMap map, IReadOnlyList<Binding> bindings,
        DependencyObject? source, Input input, CardMenuHost cardMenu, FocusAddress opener,
        Action cancelPendingFocus)
    {
        var overlay = cardMenu.RouterOverlay();
        if (overlay is not null)
        {
            var target = FocusRouter.Route(map, opener, FocusInput.ItemRemoved).Target;
            map = map with { Overlay = new FocusOverlay(overlay.Zone) { ReturnTo = target } };
        }
        return Apply(map, bindings, source, input, overlay, closeOverlay: () => CardMenuHost.CloseActive(),
            onDirection: cancelPendingFocus, closeForRestore: cardMenu.CloseForRouter);
    }

    internal static void FocusRail(Rail rail, int index, bool sameZone, Input input)
    {
        if (index < 0 || index >= rail.List.Items.Count) return;
        if (sameZone && input.Horizontal &&
            !rail.PrepareHorizontalStep(input.Key == FocusInput.Left ? -1 : 1, input.Repeat)) return;

        var item = rail.List.Items[index];
        var origin = FocusManager.GetFocusedElement();
        bool FocusItem() => !input.StillCurrent || !ReferenceEquals(origin, FocusManager.GetFocusedElement())
            || !rail.List.Items.Contains(item) || rail.FocusRoutedItem(item);
        if (FocusItem()) return;
        rail.Reveal(item);
        FocusRetry.Until(rail.List, FocusItem);
    }

    internal static FocusRoute? Apply(FocusMap map, IReadOnlyList<Binding> bindings, DependencyObject? source, Input input,
        Binding? overlay = null, Action? closeOverlay = null, Action? enterMenu = null, Action? onDirection = null,
        Action<string>? namedEdge = null, Action? closeForRestore = null, Func<FocusAddress, bool>? allowMove = null,
        Page? backBarOwner = null)
    {
        var current = overlay?.Address(source);
        for (var index = 0; current is null && index < bindings.Count; index++)
            current = bindings[index].Address(source);
        if (input.Key != FocusInput.Back)
        {
            if (current is null && map.Overlay?.CapturesDirections != true) return null;
            onDirection?.Invoke();
        }

        var route = FocusRouter.Route(map, current, input.Key);
        if (route.Kind == FocusRouteKind.Stop && input.Key == FocusInput.Up && map.Overlay is null
            && source is not null && current is { } address
            && map.Zones.FirstOrDefault(zone => zone.Count > 0)?.Id == address.ZoneId
            && (backBarOwner is null ? BackBar.FocusFrom(source) : BackBar.FocusFor(backBarOwner)))
            return new FocusRoute(FocusRouteKind.Move);

        switch (route.Kind)
        {
            case FocusRouteKind.Move when route.Target is { } target:
                if (allowMove?.Invoke(target) == false) return new FocusRoute(FocusRouteKind.Stop);
                var binding = overlay?.Zone.Id == target.ZoneId
                    ? overlay
                    : bindings.FirstOrDefault(zone => zone.Zone.Id == target.ZoneId);
                binding?.Move(target.Item, current?.ZoneId == target.ZoneId, input);
                break;
            case FocusRouteKind.CloseOverlay:
                if (route.Target is { } opener && closeForRestore is not null)
                {
                    closeForRestore();
                    bindings.FirstOrDefault(zone => zone.Zone.Id == opener.ZoneId)?.Move(opener.Item, false, input);
                }
                else closeOverlay?.Invoke();
                break;
            case FocusRouteKind.NamedEdge when route.EdgeName is { } edge:
                namedEdge?.Invoke(edge);
                break;
            case FocusRouteKind.EnterMenu:
                enterMenu?.Invoke();
                break;
        }
        return route;
    }

    internal static int? ItemIndex(Rail rail, object? item) => item is null ? null : Index(rail.List.Items.IndexOf(item));
    internal static int? Index(int index) => index < 0 ? null : index;

    internal static bool Within(DependencyObject? source, DependencyObject region)
    {
        for (var node = source; node is not null; node = VisualTreeHelper.GetParent(node))
            if (ReferenceEquals(node, region)) return true;
        return false;
    }

}
