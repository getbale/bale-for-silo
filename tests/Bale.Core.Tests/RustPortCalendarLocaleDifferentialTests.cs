using System.Globalization;
using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Calendar's texts in Rust against the C# original and its table in
/// <c>Reference/CalendarLocaleReference.cs</c> and <c>CalendarLocaleTableReference.cs</c> (slice 23, docs/rust-port.md).
/// </summary>
public class RustPortCalendarLocaleDifferentialTests
{
    internal static readonly CultureInfo[] Cultures =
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
        var rows = CalendarLocaleRows.All.ToDictionary();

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

    /// <summary>What each language says is checked in Rust, against this reference's answers (tests/fixtures/calendar-texts.json).</summary>
    [Fact]
    public void EveryCultureHasTheReferencesLanguage()
    {
        Assert.True(Cultures.Length > 300, "the runtime has no culture data");
        foreach (var culture in Cultures)
            Assert.Equal((culture, CalendarLocaleRows.Language(culture)), (culture, CalendarLocaleRows.All[BaleCoreCalendarLocale.Index(culture)].Key));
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
}
