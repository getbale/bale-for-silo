using Bale.Core.Detail;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public sealed class RatingBoxesTests
{
    private static DisplayRating R(string source, string name, string display) => new(source, name, display);

    [Fact]
    public void ShowsAtMostTheFirstTwoInTheServersOrder()
    {
        var boxes = RatingBoxes.Choose([R("tmdb", "TMDB", "7.4"), R("imdb", "IMDb", "7.6"), R("metacritic", "Metacritic", "81")]);
        Assert.Equal(["tmdb", "imdb"], boxes.Select(box => box.Source));
        Assert.Equal(["7.4", "7.6"], boxes.Select(box => box.Text));
        Assert.All(boxes, box => Assert.False(box.ShowsName));
    }

    [Fact]
    public void KeepsTheServersScaleAndSkipsBlankScores()
    {
        var boxes = RatingBoxes.Choose([R("imdb", "IMDb", " "), R("rt_critic", "RT", "95%"), R("letterboxd", "Letterboxd", " 3.9 ")]);
        Assert.Equal(["95%", "3.9"], boxes.Select(box => box.Score));
        Assert.Empty(RatingBoxes.Choose([]));
        Assert.Empty(RatingBoxes.Choose(null));
    }

    [Fact]
    public void UnknownSourcesUseOtherColoursAndShowTheServersName()
    {
        var boxes = RatingBoxes.Choose([R("kinopoisk", "Kinopoisk", "7.9"), R("imdb", "IMDb", "7.6")]);
        Assert.Equal(LayoutColors.Rating(LayoutColors.OtherRatingSource), boxes[0].Colors);
        Assert.Equal("Kinopoisk 7.9", boxes[0].Text);
        Assert.Equal(LayoutColors.Rating("imdb"), boxes[1].Colors);
        Assert.Equal("7.6", boxes[1].Text);
        Assert.Equal("other", LayoutColors.RatingKey("kinopoisk"));
        Assert.Equal("other", LayoutColors.RatingKey(null));
        Assert.Equal("trakt", LayoutColors.RatingKey("trakt"));
    }

    [Fact]
    public void TwoSourcesSharingColoursBothShowTheirNames()
    {
        var boxes = RatingBoxes.Choose([R("rt_critic", "RT", "95%"), R("rt_audience", "RT Audience", "88%")]);
        Assert.Equal(["RT 95%", "RTA 88%"], boxes.Select(box => box.Text));

        // A Rotten Tomatoes score next to a source of its own colours needs no name.
        Assert.Equal(["95%", "7.6"], RatingBoxes.Choose([R("rt_critic", "RT", "95%"), R("imdb", "IMDb", "7.6")]).Select(box => box.Text));
        // A third RT score is not shown, so it does not make the shown one name itself.
        Assert.Equal(["7.6", "95%"],
            RatingBoxes.Choose([R("imdb", "IMDb", "7.6"), R("rt_critic", "RT", "95%"), R("rt_audience", "RT Audience", "88%")])
                .Select(box => box.Text));
    }

    [Fact]
    public void GradientInkOnlyForTmdbAndLetterboxd()
    {
        Assert.Equal(["tmdb", "letterboxd"], LayoutColors.RatingSources.Where(source => LayoutColors.Rating(source).InkGradient));
        Assert.False(LayoutColors.Rating("other").InkGradient);
    }

    [Fact]
    public void EachSourceHasOneBoxWidthUnlessItsNameShows()
    {
        var boxes = RatingBoxes.Choose([R("imdb", "IMDb", "10.0"), R("rt_critic", "RT", "9%")]);
        Assert.Equal(["10", "9%"], boxes.Select(box => box.Text));
        Assert.Equal(["4.4", "100%"], boxes.Select(box => box.WidthSample));
        // Every source with its own colours has one; a box with a name fits its text.
        Assert.All(LayoutColors.RatingSources, source => Assert.NotNull(RatingBoxes.Choose([R(source, "Name", "5")])[0].WidthSample));
        Assert.All(RatingBoxes.Choose([R("rt_critic", "RT", "95%"), R("rt_audience", "RT Audience", "88%")]),
            box => Assert.Null(box.WidthSample));
        Assert.Null(RatingBoxes.Choose([R("kinopoisk", "Kinopoisk", "7.9")])[0].WidthSample);
    }

    [Theory]
    [InlineData(500, 3, 2)] // All of it.
    [InlineData(200, 3, 1)] // 150 of text and one 40 box.
    [InlineData(150, 2, 1)]
    [InlineData(60, 1, 1)] // Not even the minimum: the text gives way, the score stays.
    public void ALongMetadataLineDropsTheSecondScoreThenGenres(double width, int genres, int boxes) =>
        Assert.Equal((genres, boxes), LayoutV2Editorial.FitMetadata(3, 2, width, count => 50 * count, count => 40 * count));
}
