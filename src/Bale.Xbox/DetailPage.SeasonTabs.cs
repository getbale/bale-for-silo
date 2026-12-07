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
        if (Rail.HasFocusWithin(tab)) RevealV2Season(tab);
    }

    private void RevealV2Season(ToggleButton tab)
    {
        // Wait for both tabs' focus handlers to finish changing the row width before reading bounds.
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (!_active || !Rail.HasFocusWithin(tab) ||
                Rail.FindChild<ScrollViewer>(Seasons) is not { } scroller) return;

            Seasons.UpdateLayout();
            var tokens = LayoutV2.Tokens;
            var bounds = tab.TransformToVisual(scroller).TransformBounds(new Rect(0, 0, tab.ActualWidth, tab.ActualHeight));
            var end = scroller.ViewportWidth - (tokens.Platform.Width - tokens.ContentRight);
            var delta = bounds.Left < tokens.ContentLeft ? bounds.Left - tokens.ContentLeft
                : Math.Max(0, bounds.Right - end);
            var target = Math.Clamp(scroller.HorizontalOffset + delta, 0, scroller.ScrollableWidth);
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

    private sealed class SeasonTabChrome
    {
        private readonly ToggleButton _tab;
        private readonly TextBlock _title = new();
        private readonly TextBlock _count = new()
        {
            Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextTertiary)),
        };
        private readonly LayoutV2Pill _pill;

        internal SeasonTabChrome(ToggleButton tab, ControlTemplate template)
        {
            _tab = tab;
            var tokens = LayoutV2.Tokens;
            tab.Padding = new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0);
            LayoutV2.CenterButtonLabel(_count);
            tab.Content = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center,
                Children = { _title, _count },
            };
            _pill = LayoutV2Pill.Attach(tab, template, _title);
        }

        internal void Update(SeasonView view)
        {
            var presentation = SeasonTabPresentation.For(view.Season);
            _title.Text = view.Title;
            _count.Text = $" · {presentation.CountLabel}";
            SetFocused(Rail.HasFocusWithin(_tab));
            _pill.SetSeasonProgress(presentation.WatchedFraction);
            AutomationProperties.SetName(_tab, $"{view.Title}, {presentation.AccessibleCount}");
        }

        internal void SetFocused(bool focused) =>
            _count.Visibility = focused ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnSeasonFocus(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleButton tab && _seasonChrome.TryGetValue(tab, out var chrome))
        {
            chrome.SetFocused(true);
            RevealV2Season(tab);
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
        if (sender is ToggleButton tab && _seasonChrome.TryGetValue(tab, out var chrome)) chrome.SetFocused(false);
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
