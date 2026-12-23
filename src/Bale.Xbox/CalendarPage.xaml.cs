using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Xbox.Services;
using Windows.UI;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Bale.Xbox.Controls;

namespace Bale.Xbox;

/// <summary>
/// The provisional day-view Calendar (UI spec B.2.6). native/bale-ui draws the header, the day strip and the selected
/// day (CalendarPage.RustV2.cs) and the month picker (CalendarPage.Picker.RustV2.cs); bale-core reads and holds the
/// months (CalendarMonth). This page keeps the selection, the card to return to and every action.
/// </summary>
public sealed partial class CalendarPage : Page, IRestoresFocus
{
    /// <summary>What the selected day shows under the strip.</summary>
    private enum DayState { Loading, Cards, Empty, Error }

    private static LayoutTokens Tokens => LayoutV2.Tokens;
    private static CultureInfo UiCulture => CultureInfo.CurrentUICulture;
    private static CalendarClock Clock => CalendarClock.Of(UiCulture);
    /// <summary>What the card menu changed on the cards of the shown day, by content id.</summary>
    private readonly Dictionary<string, ItemFlags> _menuFlags = new(StringComparer.Ordinal);
    private readonly UISettings _uiSettings = new();
    private Panel? _overlayHome;
    private readonly AccessibilitySettings _accessibility = new();
    private Color _accentText;
    private string _month = string.Empty;
    private string _filterLabel = string.Empty;
    private CalendarFilter _filter = CalendarFilters.FromPreference(AppSettings.CalendarFilter);
    private DateOnly _today = DateOnly.FromDateTime(DateTime.Now);
    private DateOnly _selectedDay;
    /// <summary>The day whose cards are on screen: while a newly selected day dwells, still the one before.</summary>
    private (CalendarMonth Month, DateOnly Day)? _shown;
    private DayState _dayState = DayState.Loading;
    private string _errorText = string.Empty;
    /// <summary>The card that was opened, by its id and its place then: focus returns to it.</summary>
    private (string Id, int Index)? _return;
    private bool _active;
    private bool _refreshOnReturn;

    public CalendarPage()
    {
        InitializeComponent();
        AccentGradient.Attach(Root);
        _selectedDay = _today;
        InitRust();
        ConfigureFilter();
        ConfigurePicker();
        UpdateStrip();
        ShowLoading();
        _dayDwellTimer.Tick += OnDayDwell;
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    private Color ReleaseInk() => _accessibility.HighContrast ? _uiSettings.UIElementColor(UIElementType.WindowText) : _accentText;

    private void UpdateStrip()
    {
        _month = CalendarLocale.MonthYear(_selectedDay, UiCulture);
        _accentText = LayoutV2.FromArgb(ProfileAccent.Text);
        SyncRust();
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
        SyncRust();
        _ = LoadDayAsync();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        _active = false;
        CloseRust();
        _failure.Hide();
        StopDayDwell();
        ResetMonths();
        ClosePicker(restore: false);
        FilterMenu.Hide();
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
            _return = null;
            _selectedDay = day;
            _rustSlide += distance;
            UpdateStrip();
            if (dwell) BeginDayDwell();
            else _ = LoadDayAsync();
        }
        else if (!dwell && _dayDwellUntil is not null)
        {
            _ = LoadDayAsync();
        }
        FocusContent();
    }

    internal void FocusContent()
    {
        if (_failure.Focus()) return;
        FocusRust(RustStrip);
    }

    private void EnterGrid()
    {
        // A day still dwelling: load it now and enter its grid when it shows.
        if (_dayDwellUntil is not null)
        {
            _ = LoadDayAsync(enterGrid: true);
            return;
        }
        FocusDayGrid();
    }

    private void FocusDayGrid() => FocusRust(RustGrid);

    private void ShowLoading() => SetState(DayState.Loading);

    private void ShowLoadError(string message)
    {
        _errorText = message;
        SetState(DayState.Error);
    }

    private void OnRetry()
    {
        FocusContent();
        _ = LoadDayAsync();
    }

    private void SetState(DayState state)
    {
        _dayState = state;
        SendRustDay();
    }

    private void ShowReleases(CalendarMonth month, DateOnly day)
    {
        // A month read anew has what the menu changed.
        if (_shown != (month, day)) _menuFlags.Clear();
        _shown = (month, day);
        UpdateStrip();
        SetState(month.Releases(day) == 0 ? DayState.Empty : DayState.Cards);
        RestoreRelease();
    }

    /// <summary>The release of a card on screen; null where there is none.</summary>
    private CalendarRelease? ShownRelease(int index) => _shown is var (month, day) ? month.Release(day, index, Clock) : null;

    private void OpenRelease(int index)
    {
        // While a newly selected day dwells, the cards on screen aren't its own.
        if (ShellPage.Current is not { } shell || _shown?.Day != _selectedDay || ShownRelease(index) is not { } release) return;
        _return = (release.ContentId, index);
        _refreshOnReturn = true;
        if (release.Series is { } series) shell.OpenDetail(series);
        else shell.OpenDetail(release.ContentId, release.Type);
    }

    public void RestoreFocus()
    {
        UpdateStrip();
        if (_return is null) FocusContent();
        // A day still on its way does it when it shows.
        else if (_shown is not null) RestoreRelease();
    }

    private void RestoreRelease()
    {
        if (_return is not var (id, index) || _shown is not var (month, day)) return;
        _return = null;
        if (month.Find(day, id, index) is { } card && FocusRust(RustGrid, card)) return;
        FocusContent();
    }
}
