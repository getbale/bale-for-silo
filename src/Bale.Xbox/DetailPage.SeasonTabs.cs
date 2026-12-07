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
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private readonly SeasonTabDwell _seasonDwell = new();
    private readonly DispatcherTimer _seasonDwellTimer = new();
    private readonly UISettings _seasonScrollSettings = new();
    private (ScrollViewer Scroller, double From, double To, long Started)? _seasonScroll;

    private readonly ConditionalWeakTable<ToggleButton, SeasonTabChrome> _seasonChrome = new();

    private void OnV2SeasonsLoaded(object sender, RoutedEventArgs e)
    {
        if (Rail.FindChild<ScrollViewer>(Seasons) is not { } scroller) return;
        scroller.BringIntoViewOnFocusChange = false;
        EdgeFade.Attach(scroller, vertical: false);
    }

    private void ApplyV2SeasonTab(ToggleButton tab, SeasonView view)
    {
        var chrome = _seasonChrome.GetValue(tab, button =>
            new SeasonTabChrome(button, V2PillTemplateSource.Template));
        chrome.Update(view);
        if (Rail.HasFocusWithin(tab) && !_restoringDetailFocus) RevealV2Season(tab);
    }

    private void RevealV2Season(ToggleButton tab)
    {
        // Wait for layout so ViewportWidth and every tab's measured widths are ready.
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (!_active || _restoringDetailFocus || !Rail.HasFocusWithin(tab) ||
                Rail.FindChild<ScrollViewer>(Seasons) is not { } scroller) return;

            Seasons.UpdateLayout();
            var tokens = LayoutV2.Tokens;
            var widths = new List<SeasonTabWidths>();
            var focusedIndex = -1;
            foreach (var container in (IEnumerable<UIElement>?)Seasons.ItemsPanelRoot?.Children ?? Array.Empty<UIElement>())
            {
                if (FindChild<ToggleButton>(container) is not { } item) continue;
                if (ReferenceEquals(item, tab)) focusedIndex = widths.Count;
                widths.Add(_seasonChrome.TryGetValue(item, out var chrome)
                    ? chrome.Widths
                    : new(item.ActualWidth, item.ActualWidth));
            }
            if (focusedIndex < 0) return;

            var target = SeasonTabRowScroll.Target(
                widths,
                focusedIndex,
                scroller.HorizontalOffset,
                scroller.ViewportWidth,
                tokens.ContentLeft,
                tokens.Platform.Width - tokens.ContentRight,
                tokens.GapSmall);
            ScrollSeasonTabs(scroller, target);
        });
    }

    private void ScrollSeasonTabs(ScrollViewer scroller, double target)
    {
        var from = scroller.HorizontalOffset;
        if (_seasonScrollSettings.AnimationsEnabled && _seasonScroll is { } running
            && ReferenceEquals(running.Scroller, scroller) && running.To == target) return;

        StopSeasonScroll();
        if (target == from) return;
        if (!_seasonScrollSettings.AnimationsEnabled)
        {
            scroller.ChangeView(target, null, null, disableAnimation: true);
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

    private void StopSeasonScroll()
    {
        if (_seasonScroll is null) return;
        CompositionTarget.Rendering -= OnSeasonScrollRendering;
        _seasonScroll = null;
    }

    private void StopSeasonTabMotions()
    {
        foreach (var container in (IEnumerable<UIElement>?)Seasons.ItemsPanelRoot?.Children ?? Array.Empty<UIElement>())
        {
            if (FindChild<ToggleButton>(container) is { } tab && _seasonChrome.TryGetValue(tab, out var chrome))
                chrome.StopMotion();
        }
    }

    private sealed class SeasonTabChrome
    {
        private readonly ToggleButton _tab;
        private readonly TextBlock _title = new();
        private readonly TextBlock _count = new()
        {
            Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextTertiary)),
        };
        private readonly RectangleGeometry _countClip = new();
        private readonly LayoutV2Pill _pill;
        private Storyboard? _motion;
        private bool _initialized;
        private double _collapsedWidth;
        private double _expandedWidth;

        internal SeasonTabWidths Widths => new(_collapsedWidth, _expandedWidth);

        internal SeasonTabChrome(ToggleButton tab, ControlTemplate template)
        {
            _tab = tab;
            var tokens = LayoutV2.Tokens;
            LayoutV2.CenterButtonLabel(_count);
            _count.FontWeight = Windows.UI.Text.FontWeights.Normal;
            _count.Clip = _countClip;
            tab.Content = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
                Children = { _title, _count },
            };
            _pill = LayoutV2Pill.Attach(tab, template, _title);
            // Left-align and omit right padding so the title stays fixed while the moving pill edge clips the count.
            tab.HorizontalContentAlignment = HorizontalAlignment.Left;
            tab.Padding = new Thickness(tokens.GapMedium, 0, 0, 0);
            tab.SizeChanged += (_, args) => UpdateClip(args.NewSize.Width);
        }

        internal void Update(SeasonView view)
        {
            var presentation = SeasonTabPresentation.For(view.Season);
            _title.Text = view.Title;
            _count.Text = $" · {presentation.CountLabel}";
            _title.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            _count.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            var pad = LayoutV2.Tokens.GapMedium;
            var collapsed = Math.Ceiling(_title.DesiredSize.Width + pad * 2);
            var expanded = collapsed + Math.Ceiling(_count.DesiredSize.Width);
            if (!_initialized || _collapsedWidth != collapsed || _expandedWidth != expanded)
            {
                _collapsedWidth = collapsed;
                _expandedWidth = expanded;
                _initialized = true;
                SetFocused(Rail.HasFocusWithin(_tab), animate: false);
            }
            _pill.SetSeasonProgress(presentation.WatchedFraction);
            AutomationProperties.SetName(_tab, $"{view.Title}, {presentation.AccessibleCount}");
        }

        internal void SetFocused(bool focused, bool animate)
        {
            if (!_initialized) return;
            var target = focused ? _expandedWidth : _collapsedWidth;
            var from = double.IsNaN(_tab.Width) ? (_tab.ActualWidth > 0 ? _tab.ActualWidth : target) : _tab.Width;
            StopMotion();
            // Use explicit widths so UWP re-lays the following tabs as this pill grows or shrinks.
            _tab.Width = target;
            if (!animate || from == target)
            {
                UpdateClip(target);
                return;
            }
            _motion = new Storyboard { FillBehavior = FillBehavior.Stop };
            TopBarChrome.AddMotion(_motion, _tab, "Width", from, target,
                TopBarLayout.FocusMilliseconds, dependent: true);
            _motion.Begin();
        }

        internal void StopMotion()
        {
            _motion?.Stop();
            _motion = null;
        }

        private void UpdateClip(double width) =>
            _countClip.Rect = new Rect(0, 0, Math.Max(0, width - _collapsedWidth), LayoutV2.Tokens.PillHeight);
    }

    private void OnSeasonFocus(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleButton tab && _seasonChrome.TryGetValue(tab, out var chrome))
        {
            chrome.SetFocused(true, !_restoringDetailFocus && _seasonScrollSettings.AnimationsEnabled);
            if (!_restoringDetailFocus) RevealV2Season(tab);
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
            chrome.SetFocused(false, !_restoringDetailFocus && _seasonScrollSettings.AnimationsEnabled);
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
