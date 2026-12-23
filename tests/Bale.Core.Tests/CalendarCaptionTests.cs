using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

public class CalendarCaptionTests
{
    [Theory]
    [InlineData("episode", 1L, 2L, "21:00", "S01E02 · 9:00 PM")]
    [InlineData("episode", 1L, 2L, null, "S01E02")]
    [InlineData("episode", 0L, 1L, null, "S00E01")]
    [InlineData("episode", null, 2L, null, "E02")]
    [InlineData("episode", 1L, null, null, "")]
    [InlineData("episode", null, null, "21:00", "9:00 PM")]
    [InlineData("season_premiere", 2L, null, "21:00", "Season 2 · 9:00 PM")]
    [InlineData("season_premiere", 2L, null, null, "Season 2")]
    [InlineData("season_premiere", null, null, null, "")]
    [InlineData("movie", null, null, "21:00", "Movie")]
    [InlineData("a_later_kind", null, null, "21:00", "9:00 PM")]
    public async Task NamesWhatIsReleased(string type, long? season, long? episode, string? time, string expected) =>
        Assert.Equal(expected, await CaptionAsync("en-US", type, season, episode, time));

    /// <summary>Silo's own wording, where a language may put the number first or in the middle.</summary>
    [Theory]
    [InlineData("de", "Staffel 10")]
    [InlineData("hu", "10. évad")]
    [InlineData("zh-Hans", "第10季")]
    [InlineData("xx", "Season 10")]
    public async Task NamesASeasonInTheViewersLanguage(string language, string expected) =>
        Assert.Equal(expected, await CaptionAsync(language, "season_premiere", 10));

    [Fact]
    public async Task KeepsAMoviesReleaseKind() =>
        Assert.Equal("Digital", await CaptionAsync("en-US", "movie", badge: "digital"));

    private static async Task<string> CaptionAsync(string language, string type, long? season = null, long? episode = null, string? time = null, string? badge = null)
    {
        var release = JsonSerializer.Serialize(new
        {
            content_id = "id", type, title = "Release", series_id = "series", season_number = season, episode_number = episode, air_time = time, badges = new[] { badge },
        });
        using var server = CalendarTestSupport.Server($$"""{"events":[{"date":"2026-10-01","items":[{{release}}]}]}""");
        using var api = SettingsTestSupport.Connect(server);
        using var month = await CalendarTestSupport.ReadAsync(api, new DateOnly(2026, 10, 1));
        return Assert.Single(CalendarTestSupport.Releases(month, 0, CalendarClock.Of(CultureInfo.GetCultureInfo(language)))).Caption;
    }
}
