using System.Globalization;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Services;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private readonly Dictionary<DateOnly, Task<CalendarMonth>> _months = new();
    private SiloClient? _client;
    private string? _profile;
    private CalendarFeed? _feed;
    private CancellationTokenSource? _monthLifetime;
    private int _loadVersion;

    private void ResetMonths()
    {
        _loadVersion++;
        _monthLifetime?.Cancel();
        _monthLifetime?.Dispose();
        _monthLifetime = null;
        _months.Clear();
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

    private async Task LoadDayAsync(IEnumerable<DateOnly>? reload = null)
    {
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
                ShowReleases(items, artwork);
                _ = artwork.LoadDayAsync(items, LayoutV2.LandingArtwork.Backdrop,
                    () => Current() && ReferenceEquals(artwork, client.CalendarArtwork),
                    (index, backdrop) =>
                    {
                        var view = _cards[index];
                        if (view.Card.BackdropUrl?.OriginalString != backdrop.OriginalString)
                            view.UpdateCard(view.Card with { ImageUrl = backdrop, BackdropUrl = backdrop });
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
