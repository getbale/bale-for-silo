using System.Runtime.CompilerServices;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private readonly SeasonTabDwell _seasonDwell = new();
    private readonly DispatcherTimer _seasonDwellTimer = new();
    private readonly UISettings _seasonScrollSettings = new();
    private (ScrollViewer Scroller, double From, double To, long Started)? _seasonScroll;

    private readonly ConditionalWeakTable<ToggleButton, SeasonTabChrome> _seasonChrome = new();
    private PillRowMotion _seasonRowMotion = null!;
    private bool _seasonLayoutQueued;

    private void OnV2SeasonsLoaded(object sender, RoutedEventArgs e)
    {
        if (Rail.FindChild<ScrollViewer>(Seasons) is not { } scroller) return;
        scroller.BringIntoViewOnFocusChange = false;
        EdgeFade.Attach(scroller, vertical: false);
    }

    private IEnumerable<ToggleButton> SeasonButtons() =>
        ((IEnumerable<UIElement>?)Seasons.ItemsPanelRoot?.Children ?? Array.Empty<UIElement>())
            .Select(FindChild<ToggleButton>).OfType<ToggleButton>();

    private void ApplyV2SeasonTab(ToggleButton tab, SeasonView view)
    {
        var chrome = _seasonChrome.GetValue(tab, button =>
            new SeasonTabChrome(button, _seasonRowMotion, V2ButtonTemplateSource.Template));
        chrome.Update(view);
        if (Rail.HasFocusWithin(tab) && !_restoringDetailFocus) QueueSeasonLayout();
    }

    private void QueueSeasonLayout()
    {
        if (_seasonLayoutQueued) return;
        _seasonLayoutQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (!_seasonLayoutQueued) return;
            _seasonLayoutQueued = false;
            if (_active && !_restoringDetailFocus) LayoutAndRevealSeason();
            else _seasonRowMotion.Snap();
        });
    }

    private void LayoutAndRevealSeason()
    {
        if (Seasons.ItemsPanelRoot is not { } panel ||
            Rail.FindChild<ScrollViewer>(Seasons) is not { ViewportWidth: > 0 } scroller)
        {
            _seasonRowMotion.Flush();
            return;
        }

        var tokens = LayoutV2.Tokens;
        var tabs = SeasonButtons().ToArray();
        var widths = tabs.Select(tab => _seasonChrome.TryGetValue(tab, out var chrome)
            ? chrome.Widths : new SeasonTabWidths(tab.ActualWidth, tab.ActualWidth)).ToArray();
        int focused = Array.FindIndex(tabs, tab => Rail.HasFocusWithin(tab));
        double destination = _seasonScroll is { } running && ReferenceEquals(running.Scroller, scroller)
            ? running.To : scroller.HorizontalOffset;
        double rightInset = tokens.Platform.Width - tokens.ContentRight;
        double rowWidth = widths.Sum(width => width.Collapsed) + Math.Max(0, widths.Length - 1) * tokens.GapSmall;
        if (focused >= 0) rowWidth += widths[focused].Expanded - widths[focused].Collapsed;
        double maxOffset = Math.Max(0, tokens.ContentLeft + rowWidth + rightInset - scroller.ViewportWidth);
        double target = focused < 0 ? Math.Min(destination, maxOffset)
            : SeasonTabRowScroll.Target(widths, focused, destination, scroller.ViewportWidth,
                tokens.ContentLeft, rightInset, tokens.GapSmall);

        // A smaller final extent would make ScrollViewer clamp before the scroll could animate.
        // Keep just enough range for the current offset, then release it once the slide settles.
        if (_seasonScrollSettings.AnimationsEnabled && scroller.HorizontalOffset > maxOffset)
            panel.MinWidth = Math.Max(panel.MinWidth, scroller.ViewportWidth + scroller.HorizontalOffset
                - panel.Margin.Left - panel.Margin.Right);
        _seasonRowMotion.Flush();
        ScrollSeasonTabs(scroller, target);
    }

    private void ScrollSeasonTabs(ScrollViewer scroller, double target)
    {
        var from = scroller.HorizontalOffset;
        if (_seasonScrollSettings.AnimationsEnabled && _seasonScroll is { } running
            && ReferenceEquals(running.Scroller, scroller) && running.To == target) return;

        StopSeasonScroll(releaseExtent: false);
        if (target == from)
        {
            ReleaseSeasonScrollExtent();
            return;
        }
        if (!_seasonScrollSettings.AnimationsEnabled)
        {
            scroller.ChangeView(target, null, null, disableAnimation: true);
            ReleaseSeasonScrollExtent();
            return;
        }

        // Drive the real offset so retargets start where the tabs are drawn and the edge fade tracks the row.
        _seasonScroll = (scroller, from, target, Environment.TickCount64);
        CompositionTarget.Rendering += OnSeasonScrollRendering;
    }

    private void OnSeasonScrollRendering(object? sender, object args)
    {
        if (_seasonScroll is not { } scroll) return;
        var progress = Math.Min(1, (Environment.TickCount64 - scroll.Started) / RailView.ScrollDuration.TotalMilliseconds);
        var offset = progress == 1 ? scroll.To : scroll.From + (scroll.To - scroll.From) * (1 - Math.Pow(1 - progress, 3));
        scroll.Scroller.ChangeView(Math.Clamp(offset, 0, scroll.Scroller.ScrollableWidth), null, null, disableAnimation: true);
        if (progress == 1) StopSeasonScroll();
    }

    private void StopSeasonScroll(bool releaseExtent = true)
    {
        if (_seasonScroll is not null)
        {
            CompositionTarget.Rendering -= OnSeasonScrollRendering;
            _seasonScroll = null;
        }
        if (releaseExtent) ReleaseSeasonScrollExtent();
    }

    private void ReleaseSeasonScrollExtent()
    {
        if (Seasons.ItemsPanelRoot is { } panel && panel.MinWidth != 0) panel.MinWidth = 0;
    }

    private void StopSeasonTabMotions()
    {
        _seasonLayoutQueued = false;
        _seasonRowMotion.Snap();
    }

    private sealed class SeasonTabChrome
    {
        private readonly ToggleButton _tab;
        private readonly PillRowMotion _row;
        private readonly TextBlock _title = new();
        private readonly TextBlock _count = new()
        {
            Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextTertiary)),
        };
        private readonly PillMotion _motion;
        private readonly LayoutV2Pill _pill;
        private bool _initialized;

        internal SeasonTabWidths Widths { get; private set; }

        internal SeasonTabChrome(ToggleButton tab, PillRowMotion row, ControlTemplate template)
        {
            _tab = tab;
            _row = row;
            var tokens = LayoutV2.Tokens;
            LayoutV2.CenterButtonLabel(_count);
            _count.FontWeight = Windows.UI.Text.FontWeights.Normal;
            _motion = new PillMotion(tab, tokens.PillHeight, tokens.PillRadius, tokens.FocusLine,
                tokens.FocusLine / 2, LayoutV2.FromArgb(LayoutColors.FocusRing));
            _motion.AddInk(_title, 0, 0);
            _motion.AddInk(_count, 0, 0);
            _pill = LayoutV2Pill.Attach(tab, template, _motion.SetFill, _title);
        }

        internal void Update(SeasonView view)
        {
            var presentation = SeasonTabPresentation.For(view.Season);
            _title.Text = view.Title;
            _count.Text = $" · {presentation.CountLabel}";
            _title.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            _count.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            var tokens = LayoutV2.Tokens;
            var pad = tokens.GapMedium;
            var countLeft = pad + _title.DesiredSize.Width;
            var collapsed = Math.Ceiling(countLeft + pad);
            var widths = new SeasonTabWidths(collapsed, collapsed + Math.Ceiling(_count.DesiredSize.Width));
            Canvas.SetLeft(_title, pad);
            Canvas.SetTop(_title, (tokens.PillHeight - _title.DesiredSize.Height) / 2);
            Canvas.SetLeft(_count, countLeft);
            Canvas.SetTop(_count, (tokens.PillHeight - _count.DesiredSize.Height) / 2);
            _motion.ClipLabel(_count, countLeft, collapsed - countLeft);
            if (!_initialized || Widths != widths)
            {
                Widths = widths;
                _initialized = true;
                SetFocused(Rail.HasFocusWithin(_tab), animate: false);
            }
            _pill.SetSeasonProgress(presentation.WatchedFraction);
            AutomationProperties.SetName(_tab, $"{view.Title}, {presentation.AccessibleCount}");
        }

        internal void SetFocused(bool focused, bool animate)
        {
            if (!_initialized) return;
            _row.Resize(_motion, focused ? Widths.Expanded : Widths.Collapsed, animate);
            _motion.ShowCursor(focused, animate: false);
        }
    }

    private void OnSeasonFocus(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleButton tab && _seasonChrome.TryGetValue(tab, out var chrome))
        {
            chrome.SetFocused(true, !_restoringDetailFocus && _seasonScrollSettings.AnimationsEnabled);
            if (!_restoringDetailFocus) QueueSeasonLayout();
        }
        StopSeasonDwell();
        if (!_active || sender is not FrameworkElement { DataContext: SeasonView view }
            || ReferenceEquals(view, _selectedTab)) return;
        var index = _tabs.IndexOf(view);
        if (index < 0) return;
        _seasonDwell.Begin(index, Environment.TickCount64);
        _seasonDwellTimer.Interval = TimeSpan.FromMilliseconds(SeasonTabDwell.Milliseconds);
        _seasonDwellTimer.Start();
    }

    private void OnSeasonBlur(object sender, RoutedEventArgs e)
    {
        if (ReferenceEquals(sender, FocusManager.GetFocusedElement())) return;
        if (sender is ToggleButton tab && _seasonChrome.TryGetValue(tab, out var chrome))
        {
            chrome.SetFocused(false, !_restoringDetailFocus && _seasonScrollSettings.AnimationsEnabled);
            if (!_restoringDetailFocus) QueueSeasonLayout();
        }
        StopSeasonDwell();
    }

    private void StopSeasonDwell()
    {
        _seasonDwellTimer.Stop();
        _seasonDwell.Cancel();
    }

    private async void OnSeasonDwell(object? sender, object e)
    {
        _seasonDwellTimer.Stop();
        if (!_active || FocusManager.GetFocusedElement() is not FrameworkElement { DataContext: SeasonView view })
        {
            _seasonDwell.Cancel();
            return;
        }
        var now = Environment.TickCount64;
        if (_seasonDwell.Take(_tabs.IndexOf(view), now) is not null)
            await PickSeasonAsync(view);
        else if (_seasonDwell.Remaining(now) is > 0 and var remaining)
        {
            _seasonDwellTimer.Interval = TimeSpan.FromMilliseconds(remaining);
            _seasonDwellTimer.Start();
        }
    }

    private async void OnSeasonClick(object sender, RoutedEventArgs e)
    {
        // A press remains an explicit selection and can retry an empty or failed season.
        StopSeasonDwell();
        UpdateTabs();
        if (sender is FrameworkElement { DataContext: SeasonView view }
            && (!ReferenceEquals(view, _selectedTab) || _episodeCount == 0))
            await PickSeasonAsync(view);
    }

    private async Task PickSeasonAsync(SeasonView view)
    {
        try
        {
            // TVSeriesDetailView.swift commits a settled tab and positions the same rail at its first episode.
            _seriesOverview = false;
            await SelectTabAsync(view, firstEpisode: true);
        }
        catch (Exception ex) { Log.Error("Season select", ex); }
    }
}
