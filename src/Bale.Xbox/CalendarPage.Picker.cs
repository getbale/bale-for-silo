using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;
using Windows.System;

namespace Bale.Xbox;

/// <summary>
/// The month picker: days, months or years with the title buttons over them and Today under them. Rust draws it over
/// the shell (CalendarPage.Picker.RustV2.cs); PickerHost holds its focus, the focus router moves it (directions, Back)
/// and Select on the host chooses.
/// </summary>
public sealed partial class CalendarPage
{
    /// <summary>A title button over the grid.</summary>
    private enum PickerTitle { Month, Year }

    /// <summary>Where the picker's focus is: a title button, a cell or Today.</summary>
    private enum PickerZone { Title, Cell, Today }

    // The title buttons on show, in reading order.
    private readonly List<PickerTitle> _pickerTitles = new();
    private readonly Stack<(CalendarPickerLevel Level, DateOnly Shown, DateOnly Origin)> _pickerLevels = new();
    private bool _pickerBackPressed;
    private VirtualKey? _pickerSelectKey;
    private bool _pickerOpen;
    private CalendarPickerLevel _pickerLevel;
    private DateOnly _pickerShown;
    private DateOnly _pickerOrigin;
    private IReadOnlyList<CalendarPickerCell> _pickerCells = [];
    private PickerZone _pickerZone;
    private int _pickerIndex;
    private UIElement? _pickerRoot;
    /// <summary>The read of <see cref="_pickerRequest"/>: one of the page's months, or the picker's own (<see cref="LetPickerMonthGo"/>).</summary>
    private Task<CalendarMonth>? _pickerLoad;
    private CalendarMonth? _pickerMonth;
    private DateOnly? _pickerRequest;
    private int _pickerGeneration;

    private void ConfigurePicker()
    {
        PickerOverlay.SizeChanged += (_, _) => SendRustPicker();
        PickerHost.Title = "Calendar";
        PickerHost.KeyDown += OnPickerKeyDown;
        PickerHost.KeyUp += OnPickerKeyUp;
    }

    private void OpenPicker()
    {
        if (_rust is not { IsOpen: true } || IsPickerOpen) return;
        _pickerLevels.Clear();
        _pickerLevel = CalendarPickerLevel.Days;
        _pickerShown = _pickerOrigin = _selectedDay;
        _pickerOpen = true;
        PickerOverlay.Visibility = Visibility.Visible;
        _pickerRoot = Window.Current.Content;
        if (_pickerRoot is not null) _pickerRoot.GettingFocus += TrapPickerFocus;
        PickerOverlay.PreviewKeyDown += OnPickerPreviewKeyDown;
        PickerOverlay.PreviewKeyUp += OnPickerPreviewKeyUp;
        DrawPicker();
    }

    private void TrapPickerFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (!XamlFocusRouter.Within(args.NewFocusedElement, PickerOverlay) && !args.TrySetNewFocusedElement(PickerHost))
                args.Cancel = true;
        }
        catch (Exception ex)
        {
            Log.Error("Calendar picker focus", ex);
        }
    }

    private string CellLabel(CalendarPickerCell cell) => _pickerLevel switch
    {
        CalendarPickerLevel.Days => cell.Date.Day.ToString(UiCulture),
        CalendarPickerLevel.Months => CalendarLocale.Month(cell.Date, UiCulture),
        _ => cell.Date.Year.ToString(UiCulture),
    };

    private string TitleLabel(PickerTitle title) => title == PickerTitle.Month
        ? CalendarLocale.FullMonth(_pickerShown, UiCulture)
        : _pickerShown.Year.ToString(UiCulture);

    private string PickerDecade()
    {
        var decade = _pickerShown.Year / 10 * 10;
        return $"{decade.ToString(UiCulture)} – {(decade + 9).ToString(UiCulture)}";
    }

    private void DrawPicker(int? indexHint = null)
    {
        _pickerTitles.Clear();
        if (_pickerLevel == CalendarPickerLevel.Days) _pickerTitles.Add(PickerTitle.Month);
        if (_pickerLevel != CalendarPickerLevel.Years) _pickerTitles.Add(PickerTitle.Year);
        if (CalendarLocale.YearFirst(UiCulture)) _pickerTitles.Reverse();
        _pickerCells = CalendarDayViewState.Picker(_pickerShown, _pickerLevel, _today, PickerHasRelease);
        int columns = CalendarDayViewState.Columns(_pickerLevel);
        int initial = indexHint ?? InitialPickerIndex(_pickerCells);
        FocusPickerCell(NearestPickerIndex(initial, columns));
        if (_pickerLevel == CalendarPickerLevel.Days) _ = LoadPickerMonthAsync();
    }

    private int InitialPickerIndex(IReadOnlyList<CalendarPickerCell> cells) =>
        CalendarDayViewState.PickerEntry(cells, _pickerShown, _pickerLevel);

    private int NearestPickerIndex(int index, int columns) =>
        CalendarDayViewState.ClosestPickerCell(_pickerCells, index, columns);

    /// <summary>The focused cell, -1 when a button has focus.</summary>
    private int PickerCellIndex() => _pickerZone == PickerZone.Cell ? _pickerIndex : -1;

    private bool PickerCellEnabled(int index) => CalendarDayViewState.Contains(_pickerCells[index].Date);

    private void FocusPickerCell(int index) => FocusPicker(PickerZone.Cell, index);

    private void FocusPicker(PickerZone zone, int index = 0)
    {
        _pickerZone = zone;
        _pickerIndex = index;
        PickerHost.FocusChanged(-1, zone switch
        {
            PickerZone.Title => TitleLabel(_pickerTitles[index]),
            PickerZone.Cell => CellLabel(_pickerCells[index]),
            _ => CalendarLocale.Today(UiCulture),
        });
        SendRustPicker();
        int generation = ++_pickerGeneration;
        FocusRetry.Until(PickerOverlay, () => generation != _pickerGeneration || !IsPickerOpen ||
            PickerHost.Focus(FocusState.Programmatic));
    }

    private bool IsPickerOpen => _pickerOpen;

    private async Task LoadPickerMonthAsync()
    {
        var start = CalendarDayViewState.Month(_pickerShown).Start;
        if (LoadedMonth(start) is not null || _pickerMonth?.Start == start) return;
        if (!PrepareMonths()) return;
        if (_pickerRequest != start || _pickerLoad is null || _pickerLoad.IsFaulted || _pickerLoad.IsCanceled)
        {
            LetPickerMonthGo();
            _pickerRequest = start;
            _pickerLoad = _months.TryGetValue(start, out var shared) && !shared.IsFaulted && !shared.IsCanceled
                ? shared : LoadMonth(start);
        }

        var load = _pickerLoad;
        try
        {
            var month = await load;
            if (!IsPickerOpen || !ReferenceEquals(load, _pickerLoad) || _pickerLevel != CalendarPickerLevel.Days
                || CalendarDayViewState.Month(_pickerShown).Start != start) return;
            _pickerMonth = month;
            SendRustPicker();
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        {
            if (IsPickerOpen && ReferenceEquals(load, _pickerLoad)) Log.Error("Calendar picker month", ex);
        }
    }

    /// <summary>Disposes of the picker's month, unless it is one of the page's own. Its days keep their marks (<see cref="_pickerMonth"/>).</summary>
    private void LetPickerMonthGo()
    {
        if (_pickerLoad is { } load && !_months.ContainsValue(load)) LetGo(load);
        _pickerLoad = null;
    }

    private bool PickerHasRelease(DateOnly date) =>
        HasRelease(date) || _pickerMonth?.Releases(date) > 0;

    private void PagePicker(int direction)
    {
        var next = CalendarDayViewState.Page(_pickerShown, _pickerLevel, direction);
        if (next == _pickerShown) return;
        int index = PickerCellIndex();
        _pickerShown = next;
        DrawPicker(index >= 0 ? index : null);
    }

    private void OpenPickerLevel(CalendarPickerLevel level)
    {
        if (_pickerLevel == level) return;
        _pickerLevels.Push((_pickerLevel, _pickerShown, _pickerOrigin));
        _pickerOrigin = _pickerShown;
        _pickerLevel = level;
        DrawPicker();
    }

    /// <summary>Select on the picker: the focused title opens its level, a cell is chosen, Today selects today.</summary>
    private void ChoosePicker()
    {
        switch (_pickerZone)
        {
            case PickerZone.Title:
                OpenPickerLevel(_pickerTitles[_pickerIndex] == PickerTitle.Month ? CalendarPickerLevel.Months : CalendarPickerLevel.Years);
                break;
            case PickerZone.Cell when PickerCellEnabled(_pickerIndex):
                ChoosePickerCell(_pickerCells[_pickerIndex].Date);
                break;
            case PickerZone.Today:
                SelectPickerDay(_today);
                break;
        }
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

    private void SelectPickerDay(DateOnly date)
    {
        if (_pickerRequest == CalendarDayViewState.Month(date).Start && _pickerLoad is { IsFaulted: false, IsCanceled: false })
            _months.TryAdd(_pickerRequest.Value, _pickerLoad);
        ClosePicker(restore: false, selecting: true);
        SelectDay(date, dwell: false);
    }

    private void ClosePicker(bool restore, bool selecting = false)
    {
        if (!IsPickerOpen) return;
        _pickerOpen = false;
        _pickerGeneration++;
        if (_pickerRoot is not null) _pickerRoot.GettingFocus -= TrapPickerFocus;
        _pickerRoot = null;
        _pickerRequest = null;
        _pickerMonth = null;
        LetPickerMonthGo();
        PickerOverlay.PreviewKeyDown -= OnPickerPreviewKeyDown;
        PickerOverlay.PreviewKeyUp -= OnPickerPreviewKeyUp;
        _pickerBackPressed = false;
        _pickerSelectKey = null;
        if (selecting) FocusRust(RustStrip);
        else if (restore) FocusRust(RustMonth);
        CloseRustPicker();
        PickerOverlay.Visibility = Visibility.Collapsed;
        PickerHost.Clear();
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

    private static bool IsSelectKey(VirtualKey key) => key is VirtualKey.Enter or VirtualKey.Space or VirtualKey.GamepadA;

    /// <summary>Select chooses on its release, as the picker's buttons did; the press only arms it.</summary>
    private void OnPickerKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!IsSelectKey(e.Key)) return;
        e.Handled = true;
        if (!e.KeyStatus.WasKeyDown) _pickerSelectKey = e.Key;
    }

    private void OnPickerKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (!IsSelectKey(e.Key)) return;
        e.Handled = true;
        if (_pickerSelectKey != e.Key) return;
        _pickerSelectKey = null;
        ChoosePicker();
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
        if (_pickerZone == PickerZone.Title)
        {
            int title = _pickerIndex + direction;
            if (title >= 0 && title < _pickerTitles.Count) FocusPicker(PickerZone.Title, title);
            return;
        }
        int index = PickerCellIndex();
        if (index < 0) return;
        int columns = CalendarDayViewState.Columns(_pickerLevel);
        int next = index + direction;
        if (next < 0 || next >= _pickerCells.Count || next / columns != index / columns)
            PagePicker(direction);
        else if (PickerCellEnabled(next)) FocusPickerCell(next);
    }

    private void MovePickerVertical(int direction)
    {
        int columns = CalendarDayViewState.Columns(_pickerLevel);
        if (_pickerZone == PickerZone.Title)
        {
            if (direction < 0) return;
            FocusPickerCell(NearestPickerIndex(InitialPickerIndex(_pickerCells) % columns, columns));
        }
        else if (_pickerZone == PickerZone.Today && direction < 0)
            FocusPickerCell(NearestPickerIndex(_pickerCells.Count - columns, columns));
        else
        {
            int index = PickerCellIndex();
            if (index < 0) return;
            int next = index + direction * columns;
            if (next < 0)
            {
                // The title button above: the second one from the right half.
                if (_pickerTitles.Count > 0) FocusPicker(PickerZone.Title, index * 2 > columns ? _pickerTitles.Count - 1 : 0);
            }
            else if (next >= _pickerCells.Count) FocusPicker(PickerZone.Today);
            else if (PickerCellEnabled(next)) FocusPickerCell(next);
        }
    }
}
