#if DEBUG_SERVER
using System.Diagnostics;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Probe = Bale.Core.Layout.ScrollRowProbe;

namespace Bale.Xbox.Services;

/// <summary>
/// bale-debug.sh scroll-row: parks the focused row (a MediaRail, horizontally) or grid (a MediaGrid's GridView,
/// vertically) between cards, or walks it one card pitch in small non-animated steps, so the layout v2 edge fade can be
/// checked while the row rests off the card grid. A ListView rail or grid moves its ScrollViewer (ChangeView, no
/// animation); a rail view on the rail model moves only its strip (RailView.DebugPark), never the model. Focus and
/// EdgeFade are left alone. The parked state ends at the next key press or action=reset.
/// </summary>
internal sealed partial class DebugServer
{
    private sealed record ScrollRowTarget(string Kind, string Title, object Owner, double Pitch, bool Vertical,
        Func<double> ReadOffset, Func<double> ReadScrollable, Action<double> Move)
    {
        public double Offset => ReadOffset();
        public double Scrollable => ReadScrollable();
        public void MoveTo(double offset) => Move(offset);

        public static ScrollRowTarget Scroller(string kind, string title, ScrollViewer scroller, double pitch, bool vertical) =>
            new(kind, title, scroller, pitch, vertical,
                () => vertical ? scroller.VerticalOffset : scroller.HorizontalOffset,
                () => vertical ? scroller.ScrollableHeight : scroller.ScrollableWidth,
                offset => scroller.ChangeView(vertical ? null : offset, vertical ? offset : null, null, disableAnimation: true));

        public static ScrollRowTarget Model(string title, RailView view) =>
            new("MediaRail (rail model)", title, view, view.DebugPitch, false,
                () => view.DebugShownOffset, () => view.DebugMaxOffset, view.DebugPark);
    }

    private static WeakReference<object>? _scrollRowParked;
    private static double _scrollRowResting;
    private static DispatcherTimer? _scrollRowSlow;
    private static bool _scrollRowKeyHooked;

    private static async Task<(string Status, string Body)> OnUiScrollRowAsync(string method, IReadOnlyDictionary<string, string> query)
    {
        (string Status, string Body)? report = null;
        var body = await OnUiAsync(() => (report = ScrollRow(method, query)).Value.Body);
        return report is { } done ? done : ("500 Internal Server Error", body + "\n");
    }

    private static (string Status, string Body) ScrollRow(string method, IReadOnlyDictionary<string, string> query)
    {
        if (method == "GET")
        {
            if (query.Count != 0) return ("400 Bad Request", Probe.Usage);
            return FocusedScrollRow(out var error) is { } shown ? ("200 OK", DescribeScrollRow(shown)) : ("409 Conflict", error);
        }

        if (query.Count != 1) return ("400 Bad Request", Probe.Usage);
        var (key, value) = query.First();
        double cards = 0, seconds = 0;
        var valid = key switch
        {
            "offset" => Probe.TryParseCards(value, out cards),
            "slow" => Probe.TryParseSlowSeconds(value, out seconds),
            "action" => value == "reset",
            _ => false,
        };
        if (!valid) return ("400 Bad Request", Probe.Usage);

        var row = FocusedScrollRow(out var missing);
        if (key == "action")
        {
            var stopped = StopSlowScroll();
            if (row is null || !IsParked(row.Owner))
            {
                ForgetParkedRow();
                return ("200 OK", (stopped ? "slow scroll cancelled; " : string.Empty) + "no parked row\n");
            }

            row.MoveTo(_scrollRowResting);
            ForgetParkedRow();
            return ("200 OK", $"reset to resting offset {Probe.Number(_scrollRowResting)} epx\n" + DescribeScrollRow(row, _scrollRowResting));
        }

        if (row is null) return ("409 Conflict", missing);
        StopSlowScroll();
        var resting = Remember(row);
        HookScrollRowKeys();

        if (key == "offset")
        {
            var target = Probe.Target(resting, cards, row.Pitch, row.Scrollable);
            row.MoveTo(target);
            var clamped = Math.Abs(target - (resting + cards * row.Pitch)) > 0.01 ? " (clamped to the scroll range)" : string.Empty;
            return ("200 OK", $"parked {Probe.Number(cards)} cards from resting offset {Probe.Number(resting)} epx at {Probe.Number(target)} epx{clamped}; "
                + "next key press or action=reset ends it\n" + DescribeScrollRow(row, target));
        }

        var steps = Probe.StepCount(seconds);
        var end = Probe.SlowOffset(resting, row.Pitch, row.Scrollable, steps, steps);
        row.MoveTo(resting);
        var clock = Stopwatch.StartNew();
        var timer = new DispatcherTimer { Interval = Probe.StepInterval };
        timer.Tick += (_, _) =>
        {
            if (!ReferenceEquals(timer, _scrollRowSlow)) return;
            var step = Probe.StepAt(clock.Elapsed, seconds, steps);
            row.MoveTo(Probe.SlowOffset(resting, row.Pitch, row.Scrollable, step, steps));
            if (step < steps) return;
            StopSlowScroll();
            _scrollRowResting = end;
            Log.Info($"scroll-row: slow scroll done at {Probe.Number(end)} epx");
        };
        _scrollRowSlow = timer;
        timer.Start();
        return ("200 OK", $"slow scroll from {Probe.Number(resting)} to {Probe.Number(end)} epx over {Probe.Number(seconds)} s in {steps} steps "
            + $"of {Probe.StepInterval.TotalMilliseconds:0} ms{(end - resting < row.Pitch - 0.01 ? " (row end: less than one card)" : string.Empty)}; "
            + "a second call, a key press or action=reset cancels it\n" + DescribeScrollRow(row, resting));
    }

    private static string DescribeScrollRow(ScrollRowTarget row, double? offset = null)
    {
        var at = offset ?? row.Offset;
        var parked = IsParked(row.Owner) ? $", parked (resting {Probe.Number(_scrollRowResting)} epx)" : string.Empty;
        var slow = _scrollRowSlow is not null ? ", slow scroll running" : string.Empty;
        return $"row: {row.Kind} \"{row.Title}\" ({(row.Vertical ? "vertical" : "horizontal")})\n"
            + $"offset: {Probe.Number(at)} epx of {Probe.Number(row.Scrollable)} epx{parked}{slow}\n"
            + $"pitch: {Probe.Number(row.Pitch)} epx\n"
            + $"offset in cards: {Probe.Number(Probe.InCards(at, row.Pitch))}\n";
    }

    private static ScrollRowTarget? FocusedScrollRow(out string error)
    {
        error = string.Empty;

        if (FocusManager.GetFocusedElement() is not DependencyObject focus)
        {
            error = "nothing has focus\n";
            return null;
        }

        foreach (var node in Ancestors(focus))
        {
            switch (node)
            {
                case MediaRail { ModelView: { } view } modelRail:
                    // The rail view has no ScrollViewer: scroll-row moves its strip, and the model keeps its offset.
                    return ScrollRowTarget.Model(modelRail.Title ?? modelRail.Name, view);
                case MediaRail rail:
                    if (rail.DebugLayoutV2Slots is not { } slots || Rail.FindChild<ScrollViewer>(rail.List) is not { } railScroller)
                    {
                        error = "the focused rail has no layout v2 slots or scroller yet\n";
                        return null;
                    }

                    return ScrollRowTarget.Scroller("MediaRail", rail.Title ?? rail.Name, railScroller, slots.Pitch, vertical: false);
                case GridView grid:
                    if (Rail.FindChild<ScrollViewer>(grid) is not { } gridScroller || GridRowPitch(grid) is not { } rowPitch)
                    {
                        error = "the focused grid has no scroller or fewer than two realized rows\n";
                        return null;
                    }

                    return ScrollRowTarget.Scroller("MediaGrid", ElementName(grid), gridScroller, rowPitch, vertical: true);
            }
        }

        error = "focus is not in a MediaRail or MediaGrid\n";
        return null;
    }

    /// <summary>
    /// A grid's vertical pitch as its wrap panel lays it out (card slot height plus the row gap MediaGrid sets): the
    /// distance between the first realized container and the first container one row further down.
    /// </summary>
    private static double? GridRowPitch(GridView grid)
    {
        if (grid.ItemsPanelRoot is not { } panel) return null;
        var tops = panel.Children.OfType<FrameworkElement>()
            .Where(item => item.Visibility == Visibility.Visible && item.ActualHeight > 0)
            .Select(item => item.TransformToVisual(panel).TransformPoint(new Point(0, 0)).Y)
            .Distinct()
            .OrderBy(top => top)
            .ToList();
        for (var i = 1; i < tops.Count; i++)
        {
            if (tops[i] - tops[0] > 1) return tops[i] - tops[0];
        }

        return null;
    }

    private static bool IsParked(object owner) =>
        _scrollRowParked is { } parked && parked.TryGetTarget(out var held) && ReferenceEquals(held, owner);

    /// <summary>The resting offset: kept while this row stays parked, else the row's offset now.</summary>
    private static double Remember(ScrollRowTarget row)
    {
        if (IsParked(row.Owner)) return _scrollRowResting;
        _scrollRowParked = new(row.Owner);
        _scrollRowResting = row.Offset;
        return _scrollRowResting;
    }

    private static void ForgetParkedRow()
    {
        _scrollRowParked = null;
    }

    private static bool StopSlowScroll()
    {
        if (_scrollRowSlow is not { } timer) return false;
        _scrollRowSlow = null;
        timer.Stop();
        return true;
    }

    // The next key press (real or POST /press) ends a parked row; the page's own focus handling then scrolls as usual.
    private static void HookScrollRowKeys()
    {
        if (_scrollRowKeyHooked || Window.Current.Content is not UIElement root) return;
        _scrollRowKeyHooked = true;
        root.AddHandler(UIElement.KeyDownEvent, new KeyEventHandler((_, _) =>
        {
            if (StopSlowScroll()) Log.Info("scroll-row: key press cancelled the slow scroll");
            ForgetParkedRow();
        }), handledEventsToo: true);
    }
}
#endif
