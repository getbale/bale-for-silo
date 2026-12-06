using Bale.Core.Native;

namespace Bale.Core.Browse;

public enum FocusInput
{
    Left, Right, Up, Down, Back, Open, Restore, ItemRemoved, None,
    LeftShoulder, RightShoulder, LeftTrigger, RightTrigger, PageUp, PageDown,
}

public enum FocusRouteKind { Stop, Move, CloseOverlay, EnterMenu, NamedEdge, Pop, Home, Exit }

public readonly record struct FocusRoute(FocusRouteKind Kind, FocusAddress? Target = null, string? EdgeName = null)
{
    internal static FocusRoute Move(string zoneId, int index) => new(FocusRouteKind.Move, new(zoneId, index));
}

/// <summary>Computes a focus decision. The view owns focus realization, scrolling and restoration of its offsets.</summary>
public static class FocusRouter
{
    public static TimeSpan TopBarMenuDwell { get; } = TimeSpan.FromMilliseconds(250);

    public static FocusRoute Route(FocusMap map, FocusAddress? current, FocusInput input) =>
        BaleCoreFocusRouter.Route(map, current, input);
}
