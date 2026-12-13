using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class EpisodeRailArtworkTests
{
    private static readonly Uri Still = new("https://example.test/still");
    private static readonly Uri Wide = new("https://example.test/wide");
    private static readonly Uri Poster = new("https://example.test/poster");
    private static readonly Uri Logo = new("https://example.test/logo");

    private static readonly EpisodeCard Episode = new("episode", 1, 1, "", null, Still, null, null, null, false);
    private static readonly ItemDetail Series = new("series", "series", "", null, Logo, Wide, null, null, [],
        null, [], [], null, [], null, "", null, null, new ItemFlags(false, false, false), [])
    {
        SeriesPosterUrl = Poster,
        EpisodeRailBackdropUrl = Wide,
    };

    [Fact]
    public void StillWinsEvenWhenTitleArtIsOff()
    {
        var art = Episode.RailArtwork(Series, false, EpisodeImagePreference.Show);

        Assert.Equal(new CalendarArtwork.CardArt(Still, CalendarArtwork.ArtKind.Still), art);
    }

    [Fact]
    public void HiddenStillUsesSeriesLogoAndWideArt()
    {
        var art = Episode.RailArtwork(Series, true, EpisodeImagePreference.HideUnwatched);

        Assert.Equal(new CalendarArtwork.CardArt(Logo, CalendarArtwork.ArtKind.Logo, Poster, Wide), art);
        Assert.Equal(new CalendarArtwork.CardArt(Wide, CalendarArtwork.ArtKind.BlurredWide, null, Wide),
            Episode.RailArtwork(Series, false, EpisodeImagePreference.HideUnwatched));
        Assert.Null(Episode.RailArtwork(Series with { EpisodeRailBackdropUrl = null }, false,
            EpisodeImagePreference.HideUnwatched));
    }

    [Fact]
    public void StartedEpisodeCanShowItsStill()
    {
        var art = (Episode with { PositionSeconds = 1 }).RailArtwork(Series, true, EpisodeImagePreference.HideUnwatched);

        Assert.Equal(new CalendarArtwork.CardArt(Still, CalendarArtwork.ArtKind.Still), art);
    }

    [Fact]
    public void MissingStillAndWideArtFallBackToPosterThenRestFill()
    {
        var episode = Episode with { StillUrl = null };
        var series = Series with { EpisodeRailBackdropUrl = null };

        Assert.Equal(new CalendarArtwork.CardArt(Logo, CalendarArtwork.ArtKind.Logo, Poster),
            episode.RailArtwork(series, true, EpisodeImagePreference.Show));
        Assert.Equal(new CalendarArtwork.CardArt(Logo, CalendarArtwork.ArtKind.Logo),
            episode.RailArtwork(series with { SeriesPosterUrl = null }, true, EpisodeImagePreference.Show));
        Assert.Null(episode.RailArtwork(series with { LogoUrl = null }, true, EpisodeImagePreference.Show));
        Assert.Null(episode.RailArtwork(series, false, EpisodeImagePreference.Show));
    }
}
