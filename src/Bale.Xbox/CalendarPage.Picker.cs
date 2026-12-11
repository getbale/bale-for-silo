using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.System;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private readonly List<Button> _pickerButtons = new();
    // The title buttons on show, in reading order.
    private readonly List<Button> _pickerTitles = new();
    private readonly Stack<(CalendarPickerLevel Level, DateOnly Shown, DateOnly Origin)> _pickerLevels = new();
    private bool _pickerBackPressed;
    private CalendarPickerLevel _pickerLevel;
    private DateOnly _pickerShown;
    private DateOnly _pickerOrigin;
    private IReadOnlyList<CalendarPickerCell> _pickerCells = [];
    private Control? _pickerFocus;
    private UIElement? _pickerRoot;
    private Task<CalendarMonth>? _pickerLoad;
    private CalendarMonth? _pickerMonth;
    private DateOnly? _pickerRequest;
    private int _pickerGeneration;

    private void ConfigurePicker()
    {
        PickerScrim.Background = new SolidColorBrush(Colors.Black) { Opacity = LayoutTokens.MenuScrimOpacity };
        PickerSurface.Background = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.PanelSurface));
        PickerSurface.CornerRadius = new CornerRadius(Tokens.PanelRadius);
        PickerPanel.Margin = new Thickness(Tokens.ContentLeft, Tokens.CalendarStripTop, 0, 0);
        PickerPanel.Width = Tokens.CalendarPickerWidth;
        PickerShadowMask.RadiusX = PickerShadowMask.RadiusY = Tokens.PanelRadius;
        PickerContents.Padding = new Thickness(Tokens.GapSmall);
        PickerToday.Margin = LayoutV2.TopGap(Tokens.GapSmall);
        PickerHead.Height = Tokens.TabHeight;
        PickerDivider.Width = Tokens.Unit / 2;
        PickerDivider.Height = Tokens.TabHeight / 2;
        PickerDivider.Opacity = LayoutColors.PillSelectedOpacity;
        foreach (var button in new[] { PickerMonthButton, PickerYearButton })
        {
            var look = StylePill(button);
            button.GotFocus += (_, _) =>
            {
                look.SetActive(true);
                RefreshPickerDivider();
            };
            button.LostFocus += (_, _) =>
            {
                look.SetActive(false);
                RefreshPickerDivider();
            };
            KeepWhite(button);
        }
        StylePill(PickerToday);
        KeepWhite(PickerToday);
        StyleText(PickerDecade, Tokens.Body);
        PickerDecade.Foreground = LayoutV2.White;
        PickerDecade.FontWeight = FontWeights.SemiBold;
    }

    private static void KeepWhite(Button button)
    {
        button.Foreground = LayoutV2.White;
        button.LostFocus += (_, _) => button.Foreground = LayoutV2.White;
    }

    private void OnMonthClick(object sender, RoutedEventArgs e)
    {
        _pickerLevels.Clear();
        _pickerLevel = CalendarPickerLevel.Days;
        _pickerShown = _pickerOrigin = _selectedDay;
        PickerOverlay.Visibility = Visibility.Visible;
        _pickerRoot = Window.Current.Content;
        if (_pickerRoot is not null) _pickerRoot.GettingFocus += TrapPickerFocus;
        PickerOverlay.PreviewKeyDown += OnPickerPreviewKeyDown;
        PickerOverlay.PreviewKeyUp += OnPickerPreviewKeyUp;
        SurfaceShadow.Attach(PickerShadow, PickerShadowMask, LayoutV2.FloatingSurfaceShadow);
        DrawPicker();
    }

    private void TrapPickerFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (!XamlFocusRouter.Within(args.NewFocusedElement, PickerOverlay)
                && (_pickerFocus is null || !args.TrySetNewFocusedElement(_pickerFocus)))
                args.Cancel = true;
        }
        catch (Exception ex)
        {
            Log.Error("Calendar picker focus", ex);
        }
    }

    private void DrawPicker(int? indexHint = null)
    {
        DrawPickerHead();
        PickerToday.Content = CalendarLocale.Today(UiCulture);

        var cells = CalendarDayViewState.Picker(_pickerShown, _pickerLevel, _today, PickerHasRelease);
        int columns = CalendarDayViewState.Columns(_pickerLevel);
        var onDays = _pickerLevel == CalendarPickerLevel.Days;
        var gap = onDays ? Tokens.CalendarPickerCellGap : Tokens.GapSmall;
        // Every level is as tall as the days, so the title and Today stay where they are.
        var rowGap = onDays ? Tokens.CalendarPickerCellGap : Tokens.CalendarPickerLevelGap;
        var inset = onDays ? 0 : rowGap / 2;
        PickerGrid.Margin = new Thickness(0, Tokens.GapSmall + inset, 0, inset);
        DrawWeekdays(cells);
        PickerGrid.Children.Clear();
        PickerGrid.RowDefinitions.Clear();
        PickerGrid.ColumnDefinitions.Clear();
        _pickerButtons.Clear();
        _pickerCells = cells;
        for (int column = 0; column < columns; column++)
        {
            if (column > 0) PickerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(gap) });
            PickerGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        }

        var accent = ReleaseInk();
        for (int index = 0; index < cells.Count; index++)
        {
            if (index % columns == 0)
            {
                if (index > 0) PickerGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(rowGap) });
                PickerGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(Tokens.TabHeight) });
            }
            var cell = cells[index];
            var button = new Button
            {
                Content = _pickerLevel switch
                {
                    CalendarPickerLevel.Days => cell.Date.Day.ToString(UiCulture),
                    CalendarPickerLevel.Months => CalendarLocale.Month(cell.Date, UiCulture),
                    _ => cell.Date.Year.ToString(UiCulture),
                },
                HorizontalAlignment = HorizontalAlignment.Stretch,
                Opacity = cell.Dim ? CalendarDayViewState.DimOpacity : 1,
                IsEnabled = CalendarDayViewState.Contains(cell.Date),
            };
            var look = StylePill(button);
            button.FontWeight = FontWeights.SemiBold;
            button.Padding = new Thickness(0);
            if (cell.Today) look.SetActive(true);
            else
            {
                bool origin = _pickerLevel switch
                {
                    CalendarPickerLevel.Months => cell.Date.Year == _pickerOrigin.Year && cell.Date.Month == _pickerOrigin.Month,
                    CalendarPickerLevel.Years => cell.Date.Year == _pickerOrigin.Year,
                    _ => false,
                };
                button.Background = origin ? new SolidColorBrush(Colors.White) { Opacity = LayoutTokens.CalendarPickerOriginOpacity } : null;
            }
            button.Foreground = cell.Release ? accent : LayoutV2.White;
            void RefreshInk() => button.Foreground = !cell.Dim && _pickerLevel == CalendarPickerLevel.Days
                && PickerHasRelease(cell.Date) ? accent : LayoutV2.White;
            button.GotFocus += (_, _) =>
            {
                _pickerFocus = button;
                RefreshInk();
            };
            button.LostFocus += (_, _) => RefreshInk();
            button.Click += (_, _) => ChoosePickerCell(cell.Date);
            Grid.SetColumn(button, 2 * (index % columns));
            Grid.SetRow(button, 2 * (index / columns));
            PickerGrid.Children.Add(button);
            _pickerButtons.Add(button);
        }

        int initial = indexHint ?? InitialPickerIndex(cells);
        FocusPickerCell(NearestPickerIndex(initial, columns));
        if (_pickerLevel == CalendarPickerLevel.Days) _ = LoadPickerMonthAsync();
    }

    private void DrawPickerHead()
    {
        var decade = _pickerShown.Year / 10 * 10;
        PickerMonthButton.Content = CalendarLocale.FullMonth(_pickerShown, UiCulture);
        PickerYearButton.Content = _pickerShown.Year.ToString(UiCulture);
        PickerDecade.Text = $"{decade.ToString(UiCulture)} – {(decade + 9).ToString(UiCulture)}";
        _pickerTitles.Clear();
        if (_pickerLevel == CalendarPickerLevel.Days) _pickerTitles.Add(PickerMonthButton);
        if (_pickerLevel != CalendarPickerLevel.Years) _pickerTitles.Add(PickerYearButton);
        if (CalendarLocale.YearFirst(UiCulture)) _pickerTitles.Reverse();
        PickerMonthButton.Visibility = Show(_pickerTitles.Contains(PickerMonthButton));
        PickerYearButton.Visibility = Show(_pickerTitles.Contains(PickerYearButton));
        PickerDecade.Visibility = Show(_pickerTitles.Count == 0);
        for (int index = 0; index < _pickerTitles.Count; index++)
        {
            // One bar: the first half is round on its outer side, the last on its own, a lone button on both.
            var button = _pickerTitles[index];
            bool first = index == 0, last = index == _pickerTitles.Count - 1;
            double start = first ? Tokens.PillRadius : 0, end = last ? Tokens.PillRadius : 0;
            Grid.SetColumn(button, index);
            Grid.SetColumnSpan(button, first && last ? 2 : 1);
            button.CornerRadius = new CornerRadius(start, end, end, start);
        }
        RefreshPickerDivider();

        static Visibility Show(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;
    }

    private void RefreshPickerDivider() => PickerDivider.Visibility =
        _pickerTitles.Count == 2 && _pickerTitles.All(title => title.FocusState == FocusState.Unfocused)
            ? Visibility.Visible : Visibility.Collapsed;

    private void DrawWeekdays(IReadOnlyList<CalendarPickerCell> cells)
    {
        PickerWeekdays.Children.Clear();
        PickerWeekdays.Visibility = _pickerLevel == CalendarPickerLevel.Days ? Visibility.Visible : Visibility.Collapsed;
        if (_pickerLevel != CalendarPickerLevel.Days) return;
        PickerWeekdays.Height = Tokens.Caption.LineHeight;
        PickerWeekdays.Spacing = Tokens.CalendarPickerCellGap;
        PickerWeekdays.Margin = LayoutV2.TopGap(Tokens.CalendarPickerCellGap);
        foreach (var cell in cells.Take(CalendarDayViewState.StripCount))
        {
            var day = new TextBlock { Text = CalendarLocale.Weekday(cell.Date, UiCulture), Width = Tokens.CalendarPickerCellWidth,
                TextAlignment = TextAlignment.Center, Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextSecondary)) };
            StyleText(day, Tokens.Caption);
            PickerWeekdays.Children.Add(day);
        }
    }

    private int InitialPickerIndex(IReadOnlyList<CalendarPickerCell> cells)
    {
        for (int index = 0; index < cells.Count; index++)
        {
            var date = cells[index].Date;
            if (_pickerLevel switch
                {
                    CalendarPickerLevel.Days => date == _pickerShown,
                    CalendarPickerLevel.Months => date.Month == _pickerShown.Month,
                    _ => date.Year == _pickerShown.Year,
                }) return index;
        }
        return 0;
    }

    private int NearestPickerIndex(int index, int columns)
    {
        int column = index % columns;
        return Enumerable.Range(0, _pickerButtons.Count).Where(i => _pickerButtons[i].IsEnabled)
            .OrderBy(i => i % columns == column ? 0 : 1)
            .ThenBy(i => Math.Abs(i - index)).First();
    }

    /// <summary>The focused cell, -1 when a button has focus.</summary>
    private int PickerCellIndex() => _pickerFocus is Button button ? _pickerButtons.IndexOf(button) : -1;

    private void FocusPickerCell(int index) => FocusPicker(_pickerButtons[index]);

    private void FocusPicker(Control target)
    {
        _pickerFocus = target;
        int generation = ++_pickerGeneration;
        FocusRetry.Until(PickerOverlay, () => generation != _pickerGeneration || !IsPickerOpen ||
            target.Focus(FocusState.Programmatic));
    }

    private bool IsPickerOpen => PickerOverlay.Visibility == Visibility.Visible;

    private async Task LoadPickerMonthAsync()
    {
        var start = CalendarDayViewState.Month(_pickerShown).Start;
        if (LoadedMonth(start) is not null || _pickerMonth?.Start == start) return;
        if (!PrepareMonths()) return;
        if (_pickerRequest != start || _pickerLoad is null || _pickerLoad.IsFaulted || _pickerLoad.IsCanceled)
        {
            _pickerRequest = start;
            _monthLifetime ??= new CancellationTokenSource();
            _pickerLoad = _months.TryGetValue(start, out var shared) && !shared.IsFaulted && !shared.IsCanceled
                ? shared : _feed!.LoadMonthAsync(start, _filter, TimeZoneInfo.Local, UiCulture, _monthLifetime.Token);
        }

        var load = _pickerLoad;
        try
        {
            var month = await load;
            if (!IsPickerOpen || !ReferenceEquals(load, _pickerLoad) || _pickerLevel != CalendarPickerLevel.Days
                || CalendarDayViewState.Month(_pickerShown).Start != start) return;
            _pickerMonth = month;
            var accent = ReleaseInk();
            for (int index = 0; index < _pickerCells.Count; index++)
            {
                var cell = _pickerCells[index];
                if (!cell.Dim && PickerHasRelease(cell.Date)) _pickerButtons[index].Foreground = accent;
            }
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        {
            if (IsPickerOpen && ReferenceEquals(load, _pickerLoad)) Log.Error("Calendar picker month", ex);
        }
    }

    private bool PickerHasRelease(DateOnly date) =>
        HasRelease(date) || _pickerMonth?.Releases(date).Count > 0;

    private void PagePicker(int direction)
    {
        var next = CalendarDayViewState.Page(_pickerShown, _pickerLevel, direction);
        if (next == _pickerShown) return;
        int index = PickerCellIndex();
        _pickerShown = next;
        DrawPicker(index >= 0 ? index : null);
    }

    private void OnPickerMonthClick(object sender, RoutedEventArgs e) => OpenPickerLevel(CalendarPickerLevel.Months);

    private void OnPickerYearClick(object sender, RoutedEventArgs e) => OpenPickerLevel(CalendarPickerLevel.Years);

    private void OpenPickerLevel(CalendarPickerLevel level)
    {
        if (_pickerLevel == level) return;
        _pickerLevels.Push((_pickerLevel, _pickerShown, _pickerOrigin));
        _pickerOrigin = _pickerShown;
        _pickerLevel = level;
        DrawPicker();
    }

    private void ChoosePickerCell(DateOnly date)
    {
        if (_pickerLevel == CalendarPickerLevel.Days)
        {
            SelectPickerDay(date);
            return;
        }
        _pickerLevels.Clear();
        _pickerShown = date;
        _pickerOrigin = date;
        _pickerLevel = CalendarPickerLevel.Days;
        DrawPicker();
    }

    private void OnPickerTodayClick(object sender, RoutedEventArgs e) => SelectPickerDay(_today);

    private void SelectPickerDay(DateOnly date)
    {
        if (_pickerRequest == CalendarDayViewState.Month(date).Start && _pickerLoad is { IsFaulted: false, IsCanceled: false })
            _months.TryAdd(_pickerRequest.Value, _pickerLoad);
        ClosePicker(restore: false);
        SelectDay(date, dwell: false);
    }

    private void ClosePicker(bool restore)
    {
        if (!IsPickerOpen) return;
        _pickerGeneration++;
        if (_pickerRoot is not null) _pickerRoot.GettingFocus -= TrapPickerFocus;
        _pickerRoot = null;
        _pickerFocus = null;
        _pickerRequest = null;
        _pickerMonth = null;
        _pickerLoad = null;
        PickerOverlay.PreviewKeyDown -= OnPickerPreviewKeyDown;
        PickerOverlay.PreviewKeyUp -= OnPickerPreviewKeyUp;
        _pickerBackPressed = false;
        UiShadow.Detach(PickerShadow);
        PickerOverlay.Visibility = Visibility.Collapsed;
        if (restore) MonthButton.Focus(FocusState.Programmatic);
    }

    private void OnPickerScrimTapped(object sender, TappedRoutedEventArgs e) => ClosePicker(restore: true);

    private void OnPickerPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.GamepadB) return;
        e.Handled = true;
        _pickerBackPressed = true;
    }

    private void OnPickerPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.GamepadB) return;
        e.Handled = true;
        if (!_pickerBackPressed) return;
        _pickerBackPressed = false;
        BackPicker();
    }

    private void BackPicker()
    {
        if (_pickerLevel == CalendarPickerLevel.Days) ClosePicker(restore: true);
        else
        {
            (_pickerLevel, _pickerShown, _pickerOrigin) = _pickerLevels.Pop();
            DrawPicker();
        }
    }

    internal FocusRoute? RouteCalendarOverlay(DependencyObject? source, XamlFocusRouter.Input input)
    {
        if (FilterMenu.IsOpen)
        {
            if (input.Key == FocusInput.Back)
            {
                CloseFilter();
                return new(FocusRouteKind.Stop);
            }
            var menu = FilterMenu.RouterZone("calendar-filter-menu");
            return XamlFocusRouter.Apply(new FocusMap([], FocusBackDestination.Home)
                { Overlay = new FocusOverlay(menu.Zone) }, Array.Empty<XamlFocusRouter.Binding>(), source, input, menu);
        }

        if (!IsPickerOpen) return null;
        switch (input.Key)
        {
            case FocusInput.Back: BackPicker(); break;
            case FocusInput.Left: MovePickerHorizontal(-1); break;
            case FocusInput.Right: MovePickerHorizontal(1); break;
            case FocusInput.Up: MovePickerVertical(-1); break;
            case FocusInput.Down: MovePickerVertical(1); break;
        }
        return new(FocusRouteKind.Stop);
    }

    private void MovePickerHorizontal(int direction)
    {
        int title = _pickerTitles.IndexOf(_pickerFocus as Button ?? PickerToday);
        if (title >= 0)
        {
            if (_pickerTitles.ElementAtOrDefault(title + direction) is { } other) FocusPicker(other);
            return;
        }
        int index = PickerCellIndex();
        if (index < 0) return;
        int columns = CalendarDayViewState.Columns(_pickerLevel);
        int next = index + direction;
        if (next < 0 || next >= _pickerButtons.Count || next / columns != index / columns)
            PagePicker(direction);
        else if (_pickerButtons[next].IsEnabled) FocusPickerCell(next);
    }

    private void MovePickerVertical(int direction)
    {
        int columns = CalendarDayViewState.Columns(_pickerLevel);
        if (_pickerTitles.Contains(_pickerFocus as Button ?? PickerToday))
        {
            if (direction < 0) return;
            FocusPickerCell(NearestPickerIndex(InitialPickerIndex(_pickerCells) % columns, columns));
        }
        else if (ReferenceEquals(_pickerFocus, PickerToday) && direction < 0)
            FocusPickerCell(NearestPickerIndex(_pickerButtons.Count - columns, columns));
        else
        {
            int index = PickerCellIndex();
            if (index < 0) return;
            int next = index + direction * columns;
            if (next < 0)
            {
                // The title button above: the second one from the right half.
                if (_pickerTitles.Count > 0) FocusPicker(_pickerTitles[index * 2 > columns ? _pickerTitles.Count - 1 : 0]);
            }
            else if (next >= _pickerButtons.Count) FocusPicker(PickerToday);
            else if (_pickerButtons[next].IsEnabled) FocusPickerCell(next);
        }
    }
}
