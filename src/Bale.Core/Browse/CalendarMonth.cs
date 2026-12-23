using System.Collections.Concurrent;
using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Browse;

/// <summary>
/// One month of the Calendar, read and held by Rust (native/bale-core/src/calendar_calls.rs). Only the art of its cards
/// changes. Whoever asked for it disposes it: then it has no cards, only how many each day had.
/// </summary>
public sealed class CalendarMonth : IDisposable
{
    /// <summary>How many cards' art a day reads at the same time.</summary>
    private const int ArtReads = 8;

    private readonly BaleCoreApi _native;
    private readonly ArtworkWidths _widths;
    private readonly int[] _releases;
    private readonly Lock _gate = new();
    /// <summary>The cards whose art is being read.</summary>
    private readonly HashSet<(DateOnly Day, string Id)> _reading = [];
    private BaleCorePage? _page;

    internal CalendarMonth(BaleCoreApi native, BaleCorePage page, DateOnly start, int[] releases, ArtworkWidths widths,
        (bool TitleArt, EpisodeImagePreference EpisodeImages) settings)
    {
        _native = native;
        _page = page;
        _releases = releases;
        _widths = widths;
        Start = start;
        Settings = settings;
    }

    public DateOnly Start { get; }

    /// <summary>What the art of its cards follows.</summary>
    public (bool TitleArt, EpisodeImagePreference EpisodeImages) Settings { get; }

    /// <summary>How many releases a day has; none on a day of another month.</summary>
    public int Releases(DateOnly day) => day.Year == Start.Year && day.Month == Start.Month ? _releases[day.Day - 1] : 0;

    /// <summary>Writes a day's cards as bale_ui_calendar_set_day reads them.</summary>
    public void WriteCards(Utf8JsonWriter json, DateOnly day, CalendarClock clock)
    {
        using var cards = Ask(day, (page, index) => page.CalendarDay(index, clock));
        json.WriteRawValue(cards is null ? "[]"u8 : cards.Span, skipInputValidation: true);
    }

    /// <summary>What opening a day's card and its menu need; null where there is none.</summary>
    public CalendarRelease? Release(DateOnly day, int index, CalendarClock clock) =>
        index < 0 ? null : Ask(day, (page, at) => page.CalendarRelease(at, index, clock));

    /// <summary>Where focus returns to: the card of this title, else the one now at <paramref name="index"/> or the last; null on an empty day.</summary>
    public int? Find(DateOnly day, string contentId, int index) => Ask(day, (page, at) => page.CalendarCard(at, contentId, index));

    /// <summary>
    /// Reads the art a day's cards still want, in their order, and tells <paramref name="changed"/> in the caller's
    /// context of each card that got some. Once the day isn't shown any more no other read begins, but those under way
    /// run to their end: the session remembers what they find, and this month has it when the day is shown again.
    /// </summary>
    public Task LoadArtAsync(DateOnly day, Func<bool> isShown, Action changed)
    {
        var cards = new ConcurrentQueue<JsonElement>(Ask(day, (page, at) => page.CalendarWanted(at, DateTimeOffset.UtcNow)) ?? []);
        return Task.WhenAll(Enumerable.Range(0, Math.Min(ArtReads, cards.Count)).Select(async _ =>
        {
            while (isShown() && cards.TryDequeue(out var card))
                if (await ReadArtAsync(day, card)) changed();
        }));
    }

    public void Dispose()
    {
        lock (_gate)
        {
            _page?.Dispose();
            _page = null;
        }
    }

    private T? Ask<T>(DateOnly day, Func<BaleCorePage, int, T?> question)
    {
        if (Releases(day) == 0) return default;
        lock (_gate) return _page is { } page ? question(page, day.DayNumber - Start.DayNumber) : default;
    }

    /// <summary>Whether the card got its art. Without it the card stays as it is, and the next showing of the day asks again.</summary>
    private async Task<bool> ReadArtAsync(DateOnly day, JsonElement card)
    {
        var id = card.GetProperty("id").GetString()!;
        lock (_gate)
            if (!_reading.Add((day, id))) return false;
        try
        {
            var art = await _native.CallAsync("calendar.art", BaleCoreApiJson.Default.JsonElement, CancellationToken.None, json =>
            {
                json.WritePropertyName("card");
                card.WriteTo(json);
                _widths.Write(json);
                CalendarFeed.WriteSettings(json, "settings", Settings.TitleArt, Settings.EpisodeImages);
            }).ConfigureAwait(false);
            lock (_gate)
            {
                if (_page is not { } before) return false;
                _page = before.WithCalendarArt(day.DayNumber - Start.DayNumber, id, art);
                before.Dispose();
            }
            return true;
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or JsonException or BaleCoreException)
        {
            return false;
        }
        finally
        {
            lock (_gate) _reading.Remove((day, id));
        }
    }
}
