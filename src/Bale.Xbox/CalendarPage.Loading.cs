using System.Globalization;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private readonly Dictionary<DateOnly, Task<CalendarMonth>> _months = new();
    private SiloClient? _client;
    private string? _profile;
    private CalendarFeed? _feed;
    private CancellationTokenSource? _monthLifetime;
    private int _loadVersion;
    private readonly DispatcherTimer _dayDwellTimer = new();
    private long? _dayDwellUntil;
    private bool _resetDayScroll;
    private Task<EpisodeImagePreference>? _episodeImages;
    private Task<bool>? _showTitleArt;

    private void ResetMonths()
    {
        _loadVersion++;
        _monthLifetime?.Cancel();
        _monthLifetime?.Dispose();
        _monthLifetime = null;
        _months.Clear();
        _episodeImages = null;
        _showTitleArt = null;
    }

    private bool PrepareMonths()
    {
        var client = Session.Client;
        if (!ReferenceEquals(client, _client) || _profile != client?.ProfileId)
        {
            ResetMonths();
            _client = client;
            _profile = client?.ProfileId;
            _feed = client is null ? null : new CalendarFeed(client.Api, client.Browse);
        }

        return _feed is not null;
    }

    private Task<CalendarMonth> RequestMonth(DateOnly start)
    {
        if (_months.TryGetValue(start, out var existing) && !existing.IsFaulted && !existing.IsCanceled)
            return existing;

        _monthLifetime ??= new CancellationTokenSource();
        return _months[start] = _feed!.LoadMonthAsync(start, _filter, TimeZoneInfo.Local,
            CultureInfo.CurrentUICulture, _monthLifetime.Token);
    }

    private CalendarMonth? LoadedMonth(DateOnly day)
    {
        var start = CalendarDayViewState.Month(day).Start;
        return _months.TryGetValue(start, out var task) && task.IsCompletedSuccessfully ? task.Result : null;
    }

    private bool HasRelease(DateOnly date) => LoadedMonth(date)?.Releases(date).Count > 0;

    private void BeginDayDwell()
    {
        _loadVersion++; // Invalidate work for the previous selection while keeping its grid on screen.
        _dayDwellTimer.Stop();
        _dayDwellUntil = Environment.TickCount64 + CalendarDayDwell.Milliseconds;
        _dayDwellTimer.Interval = TimeSpan.FromMilliseconds(CalendarDayDwell.Milliseconds);
        _dayDwellTimer.Start();
    }

    private void StopDayDwell()
    {
        _dayDwellTimer.Stop();
        _dayDwellUntil = null;
    }

    private void OnDayDwell(object? sender, object args)
    {
        _dayDwellTimer.Stop();
        if (!_active || _dayDwellUntil is not { } due) return;
        var remaining = due - Environment.TickCount64;
        if (remaining > 0)
        {
            _dayDwellTimer.Interval = TimeSpan.FromMilliseconds(remaining);
            _dayDwellTimer.Start();
            return;
        }
        _ = LoadDayAsync();
    }

    private async Task LoadDayAsync(IEnumerable<DateOnly>? reload = null, bool enterGrid = false)
    {
        StopDayDwell();
        if (_resetDayScroll)
        {
            _resetDayScroll = false;
            _grid.Scroller?.ChangeView(null, 0, null, disableAnimation: true);
        }
        int version = ++_loadVersion;
        var day = _selectedDay;
        if (!PrepareMonths())
        {
            ShowLoadError(CalendarLocale.SignedOut(UiCulture));
            return;
        }

        version = _loadVersion;
        var keep = CalendarDayViewState.CacheMonths(day);
        foreach (var month in _months.Keys.Where(month => !keep.Contains(month)).ToArray())
            _months.Remove(month);

        var requests = CalendarDayViewState.RequestMonths(day)
            .Concat((reload ?? []).Where(keep.Contains)).Distinct().Select(RequestMonth).ToArray();
        if (!requests[0].IsCompletedSuccessfully) ShowLoading();
        try
        {
            var selected = await requests[0];
            if (Current())
            {
                var items = selected.Releases(day);
                var client = _client!;
                var artwork = client.CalendarArtwork;
                var episodeImages = items.Any(item => item.IsEpisode)
                    ? _episodeImages ??= client.Settings.RefreshEpisodeImagesAsync()
                    : Task.FromResult(EpisodeImagePreference.Unknown);
                var showTitleArt = items.Count > 0 ? _showTitleArt ??= client.Settings.RefreshTitleArtAsync() : null;
                var logoWidth = (int)Math.Ceiling(LayoutV2.Wide.CardWidth * LayoutTokens.CalendarLogoWidth
                    * (XamlRoot?.RasterizationScale ?? 2));
                ShowReleases(items, artwork, episodeImages.IsCompletedSuccessfully ? episodeImages.Result : null,
                    showTitleArt is { IsCompletedSuccessfully: true } ? showTitleArt.Result : null, logoWidth);
                var onStrip = XamlFocusRouter.Within(FocusManager.GetFocusedElement() as DependencyObject, DayStrip);
#if DEBUG_SERVER
                onStrip |= RustStripFocused;
#endif
                if (enterGrid && onStrip) FocusDayGrid();
                _ = artwork.LoadDayAsync(items, LayoutV2.LandingArtwork.Backdrop, episodeImages,
                    () => Current() && ReferenceEquals(artwork, client.CalendarArtwork),
                    (index, image) =>
                    {
                        _cards[index].UpdateCalendarArtwork(image);
#if DEBUG_SERVER
                        SendRustDay();
#endif
                    }, showTitleArt, logoWidth);
            }
        }
        catch (Exception ex)
        {
            if (Current()) ShowLoadError(CalendarFeed.ErrorMessage(ex));
        }

        foreach (var neighbor in requests.Skip(1))
        {
            try { await neighbor; }
            catch (Exception ex) { if (Current()) Log.Error("Calendar neighboring month", ex); }
            if (Current()) UpdateStrip();
        }

        bool Current() => _active && version == _loadVersion && ReferenceEquals(_client, Session.Client)
            && _profile == _client?.ProfileId;
    }
}
