using System.Globalization;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class CalendarCaptionTests
{
    [Theory]
    [InlineData("episode", 1L, 2L, "9:00 PM", "S01E02 · 9:00 PM")]
    [InlineData("episode", 1L, 2L, null, "S01E02")]
    [InlineData("episode", 0L, 1L, null, "S00E01")]
    [InlineData("episode", null, 2L, null, "E02")]
    [InlineData("episode", 1L, null, null, "")]
    [InlineData("episode", null, null, "9:00 PM", "9:00 PM")]
    [InlineData("season_premiere", 2L, null, "9:00 PM", "Season 2 · 9:00 PM")]
    [InlineData("season_premiere", 2L, null, null, "Season 2")]
    [InlineData("season_premiere", null, null, null, "")]
    [InlineData("movie", null, null, "9:00 PM", "Movie")]
    [InlineData("a_later_kind", null, null, "9:00 PM", "9:00 PM")]
    public void NamesWhatIsReleased(string type, long? season, long? episode, string? time, string expected) =>
        Assert.Equal(expected, CalendarLocale.Caption(Release(type, season, episode, time), CultureInfo.GetCultureInfo("en-US")));

    /// <summary>Silo's own wording, where a language may put the number first or in the middle.</summary>
    [Theory]
    [InlineData("de", "Staffel 10")]
    [InlineData("hu", "10. évad")]
    [InlineData("zh-Hans", "第10季")]
    [InlineData("xx", "Season 10")]
    public void NamesASeasonInTheViewersLanguage(string language, string expected) =>
        Assert.Equal(expected, CalendarLocale.Caption(Release("season_premiere", 10, null, null), CultureInfo.GetCultureInfo(language)));

    [Fact]
    public void KeepsAMoviesReleaseKind() =>
        Assert.Equal("Digital", CalendarLocale.Caption(Release("movie", null, null, null) with { Badges = ["DIGITAL"] },
            CultureInfo.GetCultureInfo("en-US")));

    private static CalendarItem Release(string type, long? season, long? episode, string? time) =>
        new("id", type, "Release", null, "series", season, episode, null, null, false, [], time);
}
