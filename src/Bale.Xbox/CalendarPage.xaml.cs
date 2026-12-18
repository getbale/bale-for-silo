using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Settings;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Bale.Xbox.Controls;

namespace Bale.Xbox;

/// <summary>
/// The provisional day-view Calendar (UI spec B.2.6). native/bale-ui draws the header, the day strip and the selected
/// day (CalendarPage.RustV2.cs) and the month picker (CalendarPage.Picker.RustV2.cs); this page keeps the data, the
/// selection, focus memory and every action.
/// </summary>
public sealed partial class CalendarPage : Page, IRestoresFocus
{
    /// <summary>What the selected day shows under the strip.</summary>
    private enum DayState { Loading, Cards, Empty, Error }

    private static LayoutTokens Tokens => LayoutV2.Tokens;
    private static CultureInfo UiCulture => CultureInfo.CurrentUICulture;
    // The day's grid: the Calendar's wide cards in their slots (MediaGridSpec.Calendar's token rows).
    private static RailSlotLayout Slots => LayoutV2.Wide;
    private static int Columns => Slots.VisibleSlots;
    private readonly List<CalendarCard> _cards = new();
    private readonly FocusMemory _memory = new();
    private readonly UISettings _uiSettings = new();
    private Panel? _overlayHome;
    private readonly AccessibilitySettings _accessibility = new();
    private Color _accentText;
    private string _month = string.Empty;
    private string _filterLabel = string.Empty;
    private CalendarFilter _filter = CalendarFilters.FromPreference(AppSettings.CalendarFilter);
    private DateOnly _today = DateOnly.FromDateTime(DateTime.Now);
    private DateOnly _selectedDay;
    private DateOnly? _renderedDay;
    private DayState _dayState = DayState.Loading;
    private string _errorText = string.Empty;
    private string? _returnId;
    private bool _active;
    private bool _refreshOnReturn;

    /// <summary>One release card of the selected day: its card and the art CalendarArtwork chose so far.</summary>
    private sealed class CalendarCard(MediaCard card)
    {
        public MediaCard Card { get; private set; } = card;
        public string Key => Card.ContentId;
        public string Title => Card.Title;
        public string Subtitle => Card.Subtitle ?? string.Empty;
        public CalendarArtwork.CardArt? Art { get; private set; }
        public bool ArtPending { get; private set; }

        public void UpdateCard(MediaCard card) => Card = card;

        public void UpdateArt(CalendarArtwork.CardArt? art, bool pending = false)
        {
            Art = art;
            ArtPending = pending;
        }
    }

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
            _returnId = null;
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
                var view = new CalendarCard(card);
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
        SetState(_cards.Count == 0 ? DayState.Empty : DayState.Cards);
        RestoreRelease();

        void ApplyCachedArtwork(CalendarCard view, CalendarItem item)
        {
            bool ready = artwork.TryGetCachedImage(item, LayoutV2.LandingArtwork.Backdrop,
                episodeImages, showTitleArt, logoWidth, out var art);
            view.UpdateArt(art, pending: !ready);
        }
    }

    private bool _refreshCards = true;

    private static string EpisodeCaption(CalendarItem item)
    {
        var code = item.EpisodeNumber is { } episode ? Bale.Core.Detail.EpisodeCode.Format(item.SeasonNumber, episode) : null;
        return string.Join(" · ", new[] { code, item.AirTime }.Where(value => !string.IsNullOrEmpty(value)));
    }

    private void OpenRelease(CalendarCard view)
    {
        if (ShellPage.Current is not { } shell) return;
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
        if (_returnId is null) FocusContent();
        else if (LoadedMonth(_selectedDay) is not null) RestoreRelease();
    }

    private void RestoreRelease()
    {
        if (_returnId is null) return;
        var index = _memory.ResolveRail(CalendarFocus.DayZone(_selectedDay), _cards.Select(card => card.Key).ToArray(), Slots)?.Index;
        _returnId = null;
        if (index is { } card && _cards.Count > 0 && FocusRust(RustGrid, card)) return;
        FocusContent();
    }

#if DEBUG_SERVER
    internal string DescribeFocusMemory() => XamlFocusRouter.DescribeMemory("Calendar", _memory);
#endif
}
