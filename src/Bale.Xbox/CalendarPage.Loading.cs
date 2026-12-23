using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    /// <summary>The months around the selected day. One that leaves goes through <see cref="LetGo"/>.</summary>
    private readonly Dictionary<DateOnly, Task<CalendarMonth>> _months = new();
    /// <summary>What this visit began with: it reads the settings the cards' art follows, and the other months take them from it.</summary>
    private Task<CalendarMonth>? _firstMonth;
    private SiloClient? _client;
    private string? _profile;
    private CancellationTokenSource? _monthLifetime;
    private int _loadVersion;
    private readonly DispatcherTimer _dayDwellTimer = new();
    private long? _dayDwellUntil;

    private void ResetMonths()
    {
        _loadVersion++;
        _monthLifetime?.Cancel();
        _monthLifetime?.Dispose();
        _monthLifetime = null;
        foreach (var month in _months.Values) LetGo(month);
        _months.Clear();
        _firstMonth = null;
    }

    /// <summary>Disposes of a month the page has no more use for, once it is there. The cards on screen may be its own: whoever
    /// calls this shows the next state in the same turn.</summary>
    private void LetGo(Task<CalendarMonth> load)
    {
        if (load.IsCompletedSuccessfully && ReferenceEquals(load.Result, _shown?.Month))
        {
            _shown = null;
            if (_dayState == DayState.Cards) _dayState = DayState.Loading;
        }
        _ = load.ContinueWith(static done => done.Result.Dispose(), CancellationToken.None,
            TaskContinuationOptions.OnlyOnRanToCompletion | TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
    }

    private bool PrepareMonths()
    {
        var client = Session.Client;
        if (!ReferenceEquals(client, _client) || _profile != client?.ProfileId)
        {
            ResetMonths();
            _client = client;
            _profile = client?.ProfileId;
        }

        return client is not null;
    }

    private Task<CalendarMonth> RequestMonth(DateOnly start)
    {
        if (_months.TryGetValue(start, out var existing) && !existing.IsFaulted && !existing.IsCanceled)
            return existing;

        return _months[start] = LoadMonth(start);
    }

    private Task<CalendarMonth> LoadMonth(DateOnly start)
    {
        _monthLifetime ??= new CancellationTokenSource();
        var widths = LayoutV2.LandingArtwork with
        {
            Logo = (int)Math.Ceiling(LayoutV2.Wide.CardWidth * LayoutTokens.CalendarLogoWidth * (XamlRoot?.RasterizationScale ?? 2)),
        };
        var load = _client!.Calendar.LoadMonthAsync(start, _filter, TimeZoneInfo.Local, widths, _firstMonth, _monthLifetime.Token);
        if (_firstMonth is null or { IsFaulted: true } or { IsCanceled: true }) _firstMonth = load;
        return load;
    }

    private CalendarMonth? LoadedMonth(DateOnly day)
    {
        var start = CalendarDayViewState.Month(day).Start;
        return _months.TryGetValue(start, out var task) && task.IsCompletedSuccessfully ? task.Result : null;
    }

    private bool HasRelease(DateOnly date) => LoadedMonth(date)?.Releases(date) > 0;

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
            if (_months.Remove(month, out var load)) LetGo(load);

        var requests = CalendarDayViewState.RequestMonths(day)
            .Concat((reload ?? []).Where(keep.Contains)).Distinct().Select(RequestMonth).ToArray();
        if (!requests[0].IsCompletedSuccessfully) ShowLoading();
        try
        {
            var selected = await requests[0];
            if (Current())
            {
                ShowReleases(selected, day);
                if (enterGrid && RustStripFocused) FocusDayGrid();
                _ = selected.LoadArtAsync(day, Current, () =>
                {
                    if (_shown == (selected, day)) SendRustDay();
                });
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
