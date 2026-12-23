using System.Globalization;
using Bale.Core;
using Bale.Core.Browse;

/// <summary>bale-cli calendar: the releases of some days, as Bale's Calendar orders them, with the art each card gets.</summary>
internal sealed record CalendarCommand(DateOnly Start, int Days, CalendarFilter Filter)
{
    /// <summary><c>[YYYY-MM-DD] [days, 1-31] [following|trending|all]</c>, in any order; today, a week and all by default.</summary>
    internal static bool TryParse(IEnumerable<string> arguments, out CalendarCommand command)
    {
        command = new(DateOnly.FromDateTime(DateTime.Today), 7, CalendarFilter.All);
        foreach (var argument in arguments)
        {
            if (DateOnly.TryParseExact(argument, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var start))
                command = command with { Start = start };
            else if (int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out var days) && days is >= 1 and <= 31)
                command = command with { Days = days };
            else if (argument is "following" or "trending" or "all")
                command = command with { Filter = CalendarFilters.FromPreference(argument) };
            else
                return false;
        }

        return true;
    }

    internal async Task RunAsync(SiloClient client, CancellationToken cancellationToken)
    {
        var feed = new CalendarFeed(client.Api, client.Browse);
        var totals = new SortedDictionary<string, int>(StringComparer.Ordinal);
        CalendarMonth? month = null;
        for (var offset = 0; offset < Days; offset++)
        {
            var day = Start.AddDays(offset);
            if (month is null || (month.Start.Year, month.Start.Month) != (day.Year, day.Month))
                month = await feed.LoadMonthAsync(day, Filter, TimeZoneInfo.Local, CultureInfo.CurrentCulture, cancellationToken);
            var items = month.Releases(day);
            var art = new CalendarArtwork.CardArt?[items.Count];
            await client.CalendarArtwork.LoadDayAsync(items, ArtworkWidths.Tv1080.Backdrop, client.Settings.RefreshEpisodeImagesAsync(),
                () => !cancellationToken.IsCancellationRequested, (index, image) => art[index] = image, client.Settings.RefreshTitleArtAsync());
            cancellationToken.ThrowIfCancellationRequested();

            Console.WriteLine($"## {day:yyyy-MM-dd}  ({items.Count} releases)");
            foreach (var (item, image) in items.Zip(art))
            {
                var kind = Kind(image);
                totals[kind] = totals.GetValueOrDefault(kind) + 1;
                Console.WriteLine($"   {kind,-17} {item.Title} — {CalendarLocale.Caption(item, CultureInfo.CurrentCulture)}  [{item.Type} {item.ContentId}]");
            }
        }

        Console.WriteLine($"art: {string.Join(", ", totals.Select(total => $"{total.Key} {total.Value}"))}");
    }

    private static string Kind(CalendarArtwork.CardArt? art) => art switch
    {
        null => "none",
        { Kind: CalendarArtwork.ArtKind.Logo, PosterUrl: not null } => "logo over poster",
        { Kind: var kind } => kind.ToString().ToLowerInvariant(),
    };
}
