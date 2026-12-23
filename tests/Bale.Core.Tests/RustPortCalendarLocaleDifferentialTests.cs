using System.Globalization;
using System.Text.Json;
using System.Text.RegularExpressions;
using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed <see cref="CalendarLocale"/> against the C# original and its table in
/// <c>Reference/CalendarLocaleReference.cs</c> and <c>CalendarLocaleTableReference.cs</c> (slice 23, docs/rust-port.md).
/// </summary>
public partial class RustPortCalendarLocaleDifferentialTests
{
    private static readonly CultureInfo[] Cultures =
    [
        .. CultureInfo.GetCultures(CultureTypes.AllCultures),
        .. ReferenceCalendarLocale.Locales.Keys.Select(CultureInfo.GetCultureInfo),
        .. new[] { "PT-br", "zh-TW", "zh-HK", "zh-CN", "zh-Hant-TW", "sr-Latn-RS", "xx", "xx-YY" }.Select(CultureInfo.GetCultureInfo),
    ];

    /// <summary>
    /// Every string of every locale, whether or not a pattern uses it, read from the generated Rust source. The season
    /// label is newer than the C# table.
    /// </summary>
    [Fact]
    public void TheGeneratedTableHoldsTheSameStringsAsTheOldOne()
    {
        var source = File.ReadAllLines(Path.Combine(AppContext.BaseDirectory, "bale-core-src", "calendar_locale_table.rs"));
        var rows = source.Select(line => Row().Match(line)).Where(match => match.Success).ToDictionary(
            match => match.Groups[1].Value,
            match => Token().Matches(match.Groups[2].Value).Select(token => token.Groups[1].Success ? token.Groups[1].Value + ":"
                : token.Value == "None" ? null : JsonSerializer.Deserialize<string>(token.Value)).ToArray());

        Assert.Equal(39, rows.Count);
        Assert.Equal(ReferenceCalendarLocale.Locales.Keys.Order(StringComparer.Ordinal), rows.Keys.Order(StringComparer.Ordinal));
        foreach (var (locale, copy) in ReferenceCalendarLocale.Locales)
        {
            var expected = new List<string?>();
            foreach (var parameter in typeof(ReferenceCalendarLocale.Copy).GetConstructors().Single(c => c.GetParameters().Length > 1).GetParameters())
            {
                expected.Add(JsonNamingPolicy.SnakeCaseLower.ConvertName(parameter.Name!) + ":");
                var value = typeof(ReferenceCalendarLocale.Copy).GetProperty(parameter.Name!)!.GetValue(copy);
                if (value is string[] list) expected.AddRange(list);
                else expected.Add((string?)value);
            }
            var strings = rows[locale].ToList();
            int season = strings.IndexOf("season:");
            Assert.Contains("{season}", strings[season + 1]);
            strings.RemoveRange(season, 2);
            Assert.Equal(expected, strings);
        }
    }

    [Fact]
    public void LabelsMatchTheReferenceInEveryCulture()
    {
        Assert.True(Cultures.Length > 300, "the runtime has no culture data");
        string[][] badges = [[], ["DIGITAL"], ["PHYSICAL"], ["PHYSICAL", "DIGITAL"], ["digital"], ["FINALE"]];
        foreach (var culture in Cultures)
        {
            foreach (var filter in new[] { CalendarFilter.Following, CalendarFilter.Trending, CalendarFilter.All, (CalendarFilter)9 })
                Assert.Equal(ReferenceCalendarLocale.Filter(filter, culture), CalendarLocale.Filter(filter, culture));
            Assert.Equal(ReferenceCalendarLocale.Today(culture), CalendarLocale.Today(culture));
            Assert.Equal(ReferenceCalendarLocale.Retry(culture), CalendarLocale.Retry(culture));
            Assert.Equal(ReferenceCalendarLocale.SignedOut(culture), CalendarLocale.SignedOut(culture));
            Assert.Equal(ReferenceCalendarLocale.Empty(culture), CalendarLocale.Empty(culture));
            Assert.Equal(ReferenceCalendarLocale.YearFirst(culture), CalendarLocale.YearFirst(culture));
            foreach (var list in badges)
            {
                var item = new CalendarItem("id", "movie", "", null, null, null, null, null, null, false, list, null);
                Assert.Equal(ReferenceCalendarLocale.Movie(item, culture), CalendarLocale.Movie(item, culture));
            }
        }
    }

    [Fact]
    public void DatesMatchTheReferenceInEveryCulture()
    {
        var random = new Random(23);
        DateOnly[] edges = [DateOnly.MinValue, DateOnly.MaxValue, new(1899, 12, 31), CalendarDayViewState.First, CalendarDayViewState.Last, new(2028, 2, 29)];
        foreach (var culture in Cultures)
        {
            // A full year of months covers every month name, with every weekday among its dates.
            int year = random.Next(1900, 2101);
            var dates = edges.Concat(Enumerable.Range(1, 12).Select(month => new DateOnly(year, month, random.Next(1, 29))))
                .Concat(Enumerable.Range(0, 7).Select(CalendarDayViewState.First.AddDays));
            foreach (var date in dates)
            {
                Assert.Equal(ReferenceCalendarLocale.Day(date, culture), CalendarLocale.Day(date, culture));
                Assert.Equal(ReferenceCalendarLocale.FullDate(date, culture), CalendarLocale.FullDate(date, culture));
                Assert.Equal(ReferenceCalendarLocale.MonthYear(date, culture), CalendarLocale.MonthYear(date, culture));
                Assert.Equal(ReferenceCalendarLocale.MonthYear(date, culture, full: true), CalendarLocale.MonthYear(date, culture, full: true));
                Assert.Equal(ReferenceCalendarLocale.Month(date, culture), CalendarLocale.Month(date, culture));
                Assert.Equal(ReferenceCalendarLocale.FullMonth(date, culture), CalendarLocale.FullMonth(date, culture));
                Assert.Equal(ReferenceCalendarLocale.Weekday(date, culture), CalendarLocale.Weekday(date, culture));
            }
        }
    }

    [Fact]
    public void TimesMatchTheReferenceInEveryCulture()
    {
        int[] minutes = [0, 5, 59];
        foreach (var culture in Cultures)
            for (int hour = 0; hour < 24; hour++)
            {
                var time = new TimeOnly(hour, minutes[hour % 3], 31);
                Assert.Equal(ReferenceCalendarLocale.Time(time, culture), CalendarLocale.Time(time, culture));
            }
    }

    /// <summary>A region can change its clock and its AM/PM names, to any text and length.</summary>
    [Fact]
    public void TimesMatchTheReferenceWithARegionsOwnClock()
    {
        string[] designators = ["", "a", "ΜΜ😀", "\uD83D", "{h}", new('x', 127), new('é', 500)];
        foreach (var locale in ReferenceCalendarLocale.Locales.Keys)
            foreach (var pattern in new[] { "h:mm tt", "HH:mm", "H 'h' mm" })
                foreach (var designator in designators)
                {
                    var culture = new CultureInfo(locale);
                    culture.DateTimeFormat.ShortTimePattern = pattern;
                    culture.DateTimeFormat.AMDesignator = designator;
                    culture.DateTimeFormat.PMDesignator = designator + "p";
                    foreach (var time in new[] { new TimeOnly(0, 0), new TimeOnly(11, 59), new TimeOnly(12, 0), new TimeOnly(23, 7) })
                        Assert.Equal(ReferenceCalendarLocale.Time(time, culture), CalendarLocale.Time(time, culture));
                }
    }

    /// <summary>Rust writes the numbers: no culture may give a day, month or year other digits.</summary>
    [Fact]
    public void NumbersArePlainDigitsInEveryCulture()
    {
        int[] numbers = [0, 1, 9, 10, 12, 31, 1899, 1900, 2026, 2101, 9999];
        foreach (var culture in Cultures)
            foreach (var number in numbers)
            {
                Assert.Equal(number.ToString(CultureInfo.InvariantCulture), number.ToString(culture));
                Assert.Equal(number.ToString("00", CultureInfo.InvariantCulture), number.ToString("00", culture));
            }
    }

    [GeneratedRegex("""^    \("([\w-]+)", CalendarCopy \{ (.*) \}\),$""")]
    private static partial Regex Row();

    /// <summary>A field name, a missing label or a string literal (the generator writes JSON's escapes, which Rust shares).</summary>
    [GeneratedRegex("""(\w+): |"(?:\\.|[^"\\])*"|None""")]
    private static partial Regex Token();
}
