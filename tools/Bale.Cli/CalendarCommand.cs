using System.Globalization;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Native;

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
        var card = ArtworkWidths.Tv1080;
        var widths = card with { Logo = (int)Math.Ceiling(card.Backdrop * LayoutTokens.CalendarLogoWidth) };
        var clock = CalendarClock.Of(CultureInfo.CurrentCulture);
        var totals = new SortedDictionary<string, int>(StringComparer.Ordinal);
        for (var day = Start; day < Start.AddDays(Days);)
        {
            using var month = await client.Calendar.LoadMonthAsync(day, Filter, TimeZoneInfo.Local, widths, cancellationToken: cancellationToken);
            for (; day < Start.AddDays(Days) && day.Month == month.Start.Month; day = day.AddDays(1))
            {
                await month.LoadArtAsync(day, () => !cancellationToken.IsCancellationRequested, () => { });
                cancellationToken.ThrowIfCancellationRequested();

                Console.WriteLine($"## {day:yyyy-MM-dd}  ({month.Releases(day)} releases)");
                for (var index = 0; index < month.Releases(day); index++)
                {
                    var release = month.Release(day, index, clock)!;
                    var kind = release.ArtOverPoster ? release.Art + " over poster" : release.Art;
                    totals[kind] = totals.GetValueOrDefault(kind) + 1;
                    Console.WriteLine($"   {kind,-17} {release.Title} — {release.Caption}  [{release.Type} {release.ContentId}]");
                }
            }
        }

        Console.WriteLine($"art: {string.Join(", ", totals.Select(total => $"{total.Key} {total.Value}"))}");
    }
}
