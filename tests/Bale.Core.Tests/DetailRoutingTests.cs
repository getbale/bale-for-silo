using Bale.Core.Detail;
using Xunit;

namespace Bale.Core.Tests;

public sealed class DetailRoutingTests
{
    [Theory]
    [InlineData("movie", true)]
    [InlineData("series", true)]
    [InlineData("episode", true)]
    [InlineData("season", true)]
    [InlineData("EPISODE", true)]
    [InlineData(" season ", true)]
    [InlineData("audiobook", true)]
    [InlineData("audiobooks", true)]
    [InlineData(" Audiobook ", true)]
    [InlineData("collection", false)]
    [InlineData("unknown", false)]
    [InlineData("", false)]
    [InlineData(null, false)]
    public void UsesRustDetailRoutesSupportedTypesWhenEnabled(string? type, bool expected)
    {
        Assert.Equal(expected, DetailRouting.UsesRustDetail(type, rustDetailEnabled: true));
    }

    [Theory]
    [InlineData("movie")]
    [InlineData("series")]
    [InlineData("episode")]
    [InlineData("season")]
    [InlineData("audiobook")]
    [InlineData("audiobooks")]
    public void UsesRustDetailIsFalseWhenSwitchIsDisabled(string type)
    {
        Assert.False(DetailRouting.UsesRustDetail(type, rustDetailEnabled: false));
    }

    [Theory]
    [InlineData("movie", true)]
    [InlineData("series", true)]
    [InlineData("season", true)]
    [InlineData("episode", false)]
    [InlineData("audiobook", false)]
    [InlineData("audiobooks", false)]
    public void ShowsDetailSupportingSectionsHidesEpisodesAndAudiobooks(string type, bool expected)
    {
        var detail = new ItemDetail(
            ContentId: "id-1",
            Type: type,
            Title: "Title",
            Subtitle: null,
            LogoUrl: null,
            BackdropUrl: null,
            Tagline: null,
            Overview: null,
            SourceTokens: [],
            ContentRating: null,
            Facts: [],
            QualityBadges: [],
            CreditLine: null,
            Cast: [],
            SeriesId: null,
            PlayTargetId: "id-1",
            PlaySeasonNumber: null,
            ResumeSeconds: null,
            Flags: new ItemFlags(false, false, false),
            Ratings: []);

        Assert.Equal(expected, DetailRouting.ShowsDetailSupportingSections(detail));
    }
}
