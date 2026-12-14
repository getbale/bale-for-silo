using System.Collections.ObjectModel;
using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Settings;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Documents;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;
using Windows.Foundation;
using Bale.Xbox.Controls;

namespace Bale.Xbox;

/// <summary>The provisional day-view Calendar (UI spec B.2.6).</summary>
public sealed partial class CalendarPage : Page, IRestoresFocus
{
    private static LayoutTokens Tokens => LayoutV2.Tokens;
    private static CultureInfo UiCulture => CultureInfo.CurrentUICulture;
    private readonly ObservableCollection<CardView> _cards = new();
    private readonly List<DayPill> _dayPills = new();
    private readonly MediaGrid _grid;
    private readonly CardMenuHost _cardMenu;
    private readonly FocusMemory _memory = new();
    private readonly TranslateTransform _stripTranslation = new();
    private readonly UISettings _uiSettings = new();
    private Storyboard? _stripMotion;
    private Panel? _overlayHome;
    private readonly AccessibilitySettings _accessibility = new();
    private readonly SolidColorBrush _accentText = new();
    private readonly TextBlock _month = new();
    private readonly TextBlock _filterLabel = new();
    private CalendarFilter _filter = CalendarFilters.FromPreference(AppSettings.CalendarFilter);
    private DateOnly _today = DateOnly.FromDateTime(DateTime.Now);
    private DateOnly _selectedDay;
    private DateOnly? _renderedDay;
    private string? _returnId;
    private bool _active;
    private bool _refreshOnReturn;

    private sealed record DayPill(Button Button, LayoutV2Pill Look, TextBlock Weekday, TextBlock Number, Border Today);

    public CalendarPage()
    {
        InitializeComponent();
        AccentGradient.Attach(Root);
        _selectedDay = _today;
        ApplyLayout();
        _grid = MediaGrid.Attach(Releases, _cards, MediaGridSpec.Calendar, routed: true);
        _grid.UseCalendarRows();
        _grid.CardFocused += (index, view) =>
            _memory.RememberRail(CalendarFocus.DayZone(_selectedDay), view.Key, index, index % _grid.Columns, _grid.Slots, focused: true);
        _cardMenu = new CardMenuHost(this, Releases, OpenRelease);
        ConfigureFilter();
        ConfigurePicker();
        UpdateStrip();
        ShowLoading();
        _dayDwellTimer.Tick += OnDayDwell;
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    private void ApplyLayout()
    {
        HeaderLine.Margin = new Thickness(Tokens.ContentLeft, Tokens.CalendarHeaderTop,
            Tokens.Platform.Width - Tokens.ContentRight, 0);
        StripViewport.Margin = LayoutV2.TopGap(Tokens.CalendarStripTop);
        int count = CalendarDayViewState.StripCount;
        StripViewport.Width = count * Tokens.CalendarDayWidth + (count - 1) * Tokens.GapSmall;
        StripViewport.Height = Tokens.CalendarDayHeight;
        StripViewport.Clip = new RectangleGeometry { Rect = new Rect(0, 0, StripViewport.Width, StripViewport.Height) };
        DayStrip.RenderTransform = _stripTranslation;
        DayStrip.Spacing = Tokens.GapSmall;
        StateArea.Margin = new Thickness(0, Tokens.CalendarGridTop, 0, Tokens.Platform.Height - Tokens.SafeBottom);
        EmptyDay.Spacing = LoadError.Spacing = Tokens.GapSmall;
        EmptyIcon.Child = LucideIcon.Create(LucidePaths.CalendarX, Tokens.CalendarEmptyIconSize, stroke: 1.5);
        EmptyIcon.Opacity = LayoutTokens.CalendarEmptyIconOpacity;
        StyleText(EmptyLabel, Tokens.Caption);
        StyleText(ErrorLabel, Tokens.Body);
        EmptyLabel.Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextSecondary));
        StylePill(RetryButton);
        RetryButton.Content = CalendarLocale.Retry(UiCulture);
        var monthIcon = LucideIcon.Create(LucidePaths.CalendarDays, Tokens.Body.Size);
        MonthButton.Content = HeaderContent(monthIcon, _month);
        StylePill(MonthButton, _month);
        MonthButton.Padding = HeaderPadding;
        MonthButton.MaxWidth = Tokens.ContentWidth / 2 - Tokens.GapMedium;
        MonthButton.GotFocus += (_, _) => monthIcon.Opacity = 1;
        MonthButton.LostFocus += (_, _) => monthIcon.Opacity = LayoutColors.PillLabelOpacity;
        monthIcon.Opacity = LayoutColors.PillLabelOpacity;

        for (int index = 0; index < CalendarDayViewState.StripCount; index++)
            AddDayPill(index);
    }

    private static Thickness HeaderPadding => new(Tokens.GapMedium, 0, Tokens.GapMedium, 0);

    private static StackPanel HeaderContent(params UIElement[] elements)
    {
        var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = Tokens.GapSmall,
            VerticalAlignment = VerticalAlignment.Center };
        foreach (var element in elements) panel.Children.Add(element);
        return panel;
    }

    private static void StyleText(TextBlock text, LayoutText style)
    {
        text.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(text, style);
    }

    private LayoutV2Pill StylePill(Button button, params TextBlock[] labels) =>
        LayoutV2Pill.Attach(button, PillTemplateSource.Template, labels);

    private void AddDayPill(int index)
    {
        var button = new Button { IsTabStop = index == CalendarDayViewState.StripCenter, Padding = new Thickness(0),
            HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch };
        var look = StylePill(button);
        button.Height = Tokens.CalendarDayHeight;
        button.Width = Tokens.CalendarDayWidth;
        button.CornerRadius = new CornerRadius(button.Height / 2);
        button.Padding = new Thickness(0);
        var weekday = new TextBlock { Opacity = LayoutTokens.CalendarWeekdayOpacity, TextAlignment = TextAlignment.Center };
        var number = new TextBlock { FontWeight = FontWeights.SemiBold, TextAlignment = TextAlignment.Center };
        StyleText(weekday, Tokens.Caption);
        StyleText(number, Tokens.Body);
        var labels = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        labels.Children.Add(weekday);
        labels.Children.Add(number);
        var mark = new Border { Width = Tokens.CalendarTodayWidth, Height = Tokens.CalendarTodayHeight,
            CornerRadius = new CornerRadius(Tokens.CalendarTodayHeight / 2), Background = LayoutV2.White,
            VerticalAlignment = VerticalAlignment.Bottom, HorizontalAlignment = HorizontalAlignment.Center,
            Margin = new Thickness(0, 0, 0, Tokens.CalendarTodayBottom), IsHitTestVisible = false };
        var content = new Grid { Width = Tokens.CalendarDayWidth, Height = Tokens.CalendarDayHeight };
        content.Children.Add(labels);
        content.Children.Add(mark);
        button.Content = content;
        button.Click += (_, _) =>
        {
            if (index == CalendarDayViewState.StripCenter) EnterGrid();
            else SelectDay(_selectedDay.AddDays(index - CalendarDayViewState.StripCenter), dwell: true);
        };
        button.GotFocus += (_, _) => UpdateStrip();
        button.LostFocus += (_, _) => UpdateStrip();
        _dayPills.Add(new(button, look, weekday, number, mark));
        DayStrip.Children.Add(button);
    }

    private Brush ReleaseInk() => _accessibility.HighContrast
        ? new SolidColorBrush(_uiSettings.UIElementColor(UIElementType.WindowText))
        : _accentText;

    private void UpdateStrip()
    {
        _month.Text = CalendarLocale.MonthYear(_selectedDay, UiCulture);
        AutomationProperties.SetName(MonthButton, _month.Text);
        var strip = CalendarDayViewState.Strip(_selectedDay);
        _accentText.Color = LayoutV2.FromArgb(ProfileAccent.Text);
        var accent = ReleaseInk();
        for (int index = 0; index < _dayPills.Count; index++)
        {
            var (date, opacity) = strip[index];
            var (button, look, weekday, number, today) = _dayPills[index];
            look.SetActive(date == _selectedDay);
            button.Opacity = opacity;
            button.IsEnabled = CalendarDayViewState.Contains(date);
            weekday.Text = CalendarLocale.Weekday(date, UiCulture);
            number.Text = CalendarLocale.Day(date, UiCulture);
            weekday.Foreground = button.Foreground;
            number.Foreground = HasRelease(date) ? accent : button.Foreground;
            today.Visibility = date == _today ? Visibility.Visible : Visibility.Collapsed;
            AutomationProperties.SetName(button, CalendarLocale.FullDate(date, UiCulture));
        }
#if DEBUG_SERVER
        SyncRust();
#endif
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        _active = true;
        if (CalendarOverlays.Parent is Panel parent && ShellPage.Current?.CalendarOverlayLayer is { } shellOverlay
            && !ReferenceEquals(parent, shellOverlay))
        {
            _overlayHome = parent;
            parent.Children.Remove(CalendarOverlays);
            shellOverlay.Children.Add(CalendarOverlays);
        }
        _today = DateOnly.FromDateTime(DateTime.Now);
        if (_refreshOnReturn) ResetMonths();
        _refreshOnReturn = false;
#if DEBUG_SERVER
        SyncRust();
#endif
        _ = LoadDayAsync();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        _active = false;
#if DEBUG_SERVER
        CloseRust();
#endif
        StopDayDwell();
        ResetMonths();
        ClosePicker(restore: false);
        FilterMenu.Hide();
        _stripMotion?.Stop();
        if (_overlayHome is { } home && CalendarOverlays.Parent is Panel panel)
        {
            panel.Children.Remove(CalendarOverlays);
            home.Children.Add(CalendarOverlays);
            _overlayHome = null;
        }
    }

    private void SelectDay(DateOnly day, bool dwell)
    {
        if (!CalendarDayViewState.Contains(day)) return;
        if (day != _selectedDay)
        {
            int distance = day.DayNumber - _selectedDay.DayNumber;
            _returnId = null;
            _selectedDay = day;
#if DEBUG_SERVER
            _rustSlide += distance;
#endif
            _resetDayScroll = true;
            UpdateStrip();
            SlideStrip(distance);
            if (dwell) BeginDayDwell();
            else _ = LoadDayAsync();
        }
        else if (!dwell && _dayDwellUntil is not null)
        {
            _ = LoadDayAsync();
        }
        FocusContent();
    }

    private void SlideStrip(int distance)
    {
        _stripMotion?.Stop();
        if (!_uiSettings.AnimationsEnabled || Math.Abs(distance) >= CalendarDayViewState.StripCount) return;
        var slide = new DoubleAnimation
        {
            From = distance * (Tokens.CalendarDayWidth + Tokens.GapSmall),
            To = 0,
            Duration = RailView.ScrollDuration,
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut },
        };
        Storyboard.SetTarget(slide, _stripTranslation);
        Storyboard.SetTargetProperty(slide, nameof(TranslateTransform.X));
        _stripMotion = new Storyboard();
        _stripMotion.Children.Add(slide);
        _stripMotion.Begin();
    }

    private Button SelectedPill => _dayPills[CalendarDayViewState.StripCenter].Button;

    internal void FocusContent()
    {
#if DEBUG_SERVER
        if (FocusRust(RustStrip)) return;
#endif
        FocusRetry.Until(SelectedPill, () => !_active || SelectedPill.Focus(FocusState.Programmatic));
    }

    private void EnterGrid()
    {
        if (TryEnterPendingDay(SelectedPill)) return;
        FocusDayGrid();
    }

    private void FocusDayGrid()
    {
#if DEBUG_SERVER
        if (FocusRust(RustGrid)) return;
#endif
        if (_grid.Count > 0) _grid.FocusAt(0);
        else if (LoadError.Visibility == Visibility.Visible && StateArea.Visibility == Visibility.Visible)
            RetryButton.Focus(FocusState.Programmatic);
    }

    private void ShowLoading() => SetState(loading: true);

    private void ShowLoadError(string message)
    {
        ErrorLabel.Text = message;
        SetState(error: true);
        if (_active && ReferenceEquals(FocusManager.GetFocusedElement(), SelectedPill))
            RetryButton.Focus(FocusState.Programmatic);
    }

    private void OnRetry(object sender, RoutedEventArgs e)
    {
        FocusContent();
        _ = LoadDayAsync();
    }

    private void SetState(bool loading = false, bool error = false, bool empty = false)
    {
        StateArea.Visibility = loading || error || empty ? Visibility.Visible : Visibility.Collapsed;
        Releases.Visibility = StateArea.Visibility == Visibility.Visible ? Visibility.Collapsed : Visibility.Visible;
        LoadingSkeleton.Show(LoadingTiles, loading, tiles =>
            LoadingSkeleton.Rows(tiles, LayoutV2.Wide, 0, Tokens.CalendarGridPitch,
                Tokens.CardRadius, bottom: Tokens.SafeBottom - Tokens.CalendarGridTop));
        LoadError.Visibility = error ? Visibility.Visible : Visibility.Collapsed;
        EmptyDay.Visibility = empty ? Visibility.Visible : Visibility.Collapsed;
#if DEBUG_SERVER
        SendRustDay();
#endif
    }

    private void ShowReleases(IReadOnlyList<CalendarItem> items, CalendarArtwork artwork,
        EpisodeImagePreference? episodeImages, bool? showTitleArt, int logoWidth)
    {
        if (_renderedDay != _selectedDay || !_cards.Select(card => card.Key).SequenceEqual(items.Select(item => item.ContentId))
            || _refreshCards)
        {
            _cards.Clear();
            foreach (var item in items)
            {
                string? caption = item.IsEpisode ? EpisodeCaption(item) : CalendarLocale.Movie(item, UiCulture);
                var card = new MediaCard(item.ContentId, item.Type, item.Title, caption, null,
                    null, null, null, null, null, null, null, item.SeriesId, [], null, null, null).WithPlayed(item.Watched);
                var view = _grid.Card(card, string.Empty);
                ApplyCachedArtwork(view, item);
                _cards.Add(view);
            }
            _renderedDay = _selectedDay;
            _refreshCards = false;
        }
        else
        {
            // A cached day can still hold a still from an earlier settings read.
            for (int index = 0; index < items.Count; index++)
            {
                ApplyCachedArtwork(_cards[index], items[index]);
            }
        }

        UpdateStrip();
        if (_cards.Count == 0) SetEmptyCopy();
        SetState(empty: _cards.Count == 0);
        RestoreRelease();

        void ApplyCachedArtwork(CardView view, CalendarItem item)
        {
            bool ready = artwork.TryGetCachedImage(item, LayoutV2.LandingArtwork.Backdrop,
                episodeImages, showTitleArt, logoWidth, out var art);
            view.UpdateCalendarArtwork(art, pending: !ready);
        }
    }

    private bool _refreshCards = true;

    private static string EpisodeCaption(CalendarItem item)
    {
        var code = item.EpisodeNumber is { } episode ? Bale.Core.Detail.EpisodeCode.Format(item.SeasonNumber, episode) : null;
        return string.Join(" · ", new[] { code, item.AirTime }.Where(value => !string.IsNullOrEmpty(value)));
    }

    private void SetEmptyCopy()
    {
        var parts = CalendarLocale.Empty(UiCulture).Split("{date}", StringSplitOptions.None);
        EmptyLabel.Inlines.Clear();
        EmptyLabel.Inlines.Add(new Run { Text = parts[0] });
        EmptyLabel.Inlines.Add(new Run { Text = CalendarLocale.FullDate(_selectedDay, UiCulture),
            Foreground = LayoutV2.White, FontWeight = FontWeights.SemiBold });
        if (parts.Length > 1) EmptyLabel.Inlines.Add(new Run { Text = parts[1] });
    }

    private void OnReleaseClick(object sender, ItemClickEventArgs e) => OpenRelease(e.ClickedItem);

    private void OpenRelease(object item)
    {
        if (item is not CardView view || ShellPage.Current is not { } shell) return;
        var release = LoadedMonth(_selectedDay)?.Releases(_selectedDay).FirstOrDefault(candidate => candidate.ContentId == view.Key);
        if (release is null) return;
        _returnId = view.Key;
        _refreshOnReturn = _refreshCards = true;
        if (release.SeriesEntry is { } series) shell.OpenDetail(series);
        else shell.OpenDetail(release.ContentId, release.Type);
    }

    public void RestoreFocus()
    {
        UpdateStrip();
        if (_returnId is null)
        {
            if (_grid.IndexAtSource(FocusManager.GetFocusedElement() as DependencyObject) is null) FocusContent();
        }
        else if (LoadedMonth(_selectedDay) is not null) RestoreRelease();
    }

    private void RestoreRelease()
    {
        if (_returnId is null) return;
        var index = _memory.ResolveRail(CalendarFocus.DayZone(_selectedDay), _cards.Select(card => card.Key).ToArray(), _grid.Slots)?.Index;
        _returnId = null;
#if DEBUG_SERVER
        if (index is { } card && _cards.Count > 0 && FocusRust(RustGrid, card)) return;
#endif
        if (index is { } target && _grid.Count > 0) _grid.FocusAt(target, animate: false);
        else FocusContent();
    }

#if DEBUG_SERVER
    internal string DescribeFocusMemory() => XamlFocusRouter.DescribeMemory("Calendar", _memory);
#endif
}
