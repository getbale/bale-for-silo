using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class PlaybackSummaryTests
{
    [Fact]
    public void MovieWithOneVersionUsesAutoAndDoesNotGuessAudioCapabilities()
    {
        var movie = Item("m");
        Assert.Equal(new PlaybackSummaryValues("Auto · 4K · HDR", "Auto", "English · SRT")
            { EditorialSubtitles = "English", EditorialQuality = "4K" }, PlaybackSummaryValues.For(movie));
        movie.Versions[0].EffectiveAudioTrackIndex = 0;
        Assert.Equal("Auto", PlaybackSummaryValues.For(movie).Audio);
    }

    [Fact]
    public void MovieWithSeveralVersionsUsesTheBestQualityInsideTheLastPlayedEdition()
    {
        var movie = Item("m") with { Versions = [.. Item("m").Versions, new FileVersion { FileId = "1080", Resolution = "1080p" }] };
        Assert.Equal("Auto · 4K · HDR", PlaybackSummaryValues.For(movie).Version);
        Assert.Equal("Auto · 4K · HDR", PlaybackSummaryValues.For(movie with { LastFileId = "1080" }).Version);
        Assert.Equal("Auto · 1080P", PlaybackSummaryValues.For(movie, preferredQuality: "1080p").Version);
    }

    [Fact]
    public void LaterExplicitSelectionsHaveNoAutoAnnotations()
    {
        var values = PlaybackSummaryValues.For(Item("m"), "file", 0, -1);
        Assert.Equal(new PlaybackSummaryValues("4K · HDR", "English · EAC3 · 5.1", "Off")
            { EditorialAudio = "English 5.1", EditorialSubtitles = "off", EditorialQuality = "4K" }, values);
        Assert.Equal("Auto · 4K · HDR", PlaybackSummaryValues.For(Item("m"), "missing").Version);
    }

    [Fact]
    public void UnknownAudioPreventsAnUnfoundedSubtitleAutoPreview()
    {
        var movie = Item("m") with { EffectiveSubtitleMode = "off" };
        Assert.Equal("English · SRT", PlaybackSummaryValues.For(movie).Subtitles);
        Assert.Equal("Auto · None", PlaybackSummaryValues.For(movie, automaticAudioResolutionKnown: true).Subtitles);
        Assert.Equal("Auto · None", PlaybackSummaryValues.For(movie, selectedAudioTrackIndex: 0).Subtitles);
    }

    [Fact]
    public void ServerSubtitlePreferencesAndEffectiveAudioBeatProfileFallbacks()
    {
        var movie = Item("m") with { EffectiveSubtitleLanguage = "en", EffectiveSubtitleMode = "always" };
        movie.Versions[0].AudioTracks!.Add(new AudioTrack { Language = "fre" });
        movie.Versions[0].EffectiveAudioTrackIndex = 1;
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(movie.Versions[0], "en", new(["aac", "eac3"]));
        var values = PlaybackSummaryValues.For(movie, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: automaticAudio,
            subtitleAutoContext: new SubtitleAutoContext("fr", "off"));
        Assert.Equal("Auto · French", values.Audio);
        Assert.Equal("Auto · English · SRT", values.Subtitles);
    }

    [Fact]
    public void DeviceAudioOrdinalFeedsTheReadoutAndTheSameSubtitleAutoContext()
    {
        var movie = Item("m") with { EffectiveSubtitleLanguage = "es", EffectiveSubtitleMode = "auto" };
        var version = movie.Versions[0];
        version.Resolution = "1080p";
        version.AudioTracks!.Add(new() { Language = "spa", Codec = "ac3", Channels = 6 });
        version.SubtitleTracks = [new() { Language = "es", Codec = "srt" }];
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, "es", new(["aac", "ac3", "eac3"]));
        var state = new PlaybackSummaryState();
        var values = state.Update(movie, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: automaticAudio);
        Assert.Equal("Auto · Spanish · AC3 · 5.1", values.Audio);
        Assert.Equal("Auto · None", values.Subtitles);
        Assert.Equal("Directed by … · Spanish 5.1 · Subtitles off · HD", LayoutV2Editorial.Details("Directed by …", values));
        var subtitlesOn = state.Update(movie, selectedAudioTrackIndex: 0,
            automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: automaticAudio);
        Assert.Equal("Auto · Spanish · SRT", subtitlesOn.Subtitles);
        Assert.Equal("English 5.1 · Subtitles Spanish · HD", LayoutV2Editorial.Details(null, subtitlesOn));
        Assert.Equal("Auto", state.Update(movie, automaticAudioResolutionKnown: false, automaticAudioTrackOrdinal: automaticAudio).Audio);
    }

    [Fact]
    public void PendingAutoResetDoesNotLetStaleEffectiveAudioReplaceTheResolvedOrdinal()
    {
        var movie = Item("m") with { EffectiveSubtitleLanguage = "en", EffectiveSubtitleMode = "auto" };
        var version = movie.Versions[0];
        version.AudioTracks!.Add(new() { Language = "spa", Codec = "ac3", Channels = 6 });
        version.EffectiveAudioTrackIndex = 1;
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, "en", new(["aac", "eac3"]), new(null));
        var values = PlaybackSummaryValues.For(movie, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: automaticAudio);
        Assert.Equal("Auto · English · EAC3 · 5.1", values.Audio);
        Assert.Equal("Auto · None", values.Subtitles);
    }

    [Theory]
    [InlineData("series")]
    [InlineData("season")]
    public void EpisodeAudioResolutionUsesThePlayTargetsVersionAndRetainsItDuringTransitions(string type)
    {
        var container = Item("s", type);
        var episode = Item("e1", "episode");
        episode.Versions[0].AudioTracks = [new() { Language = "spa", Codec = "ac3", Channels = 6 }];
        var state = new PlaybackSummaryState();
        Assert.Equal(PlaybackSummaryValues.Empty, state.Update(container, "e1", Item("wrong", "episode"),
            automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: 0));
        var values = state.Update(container, "e1", episode, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: 0);
        Assert.Equal("Auto · Spanish · AC3 · 5.1", values.Audio);
        Assert.Equal(values, state.Update(container, "e2", transitioning: true, automaticAudioResolutionKnown: true));
    }

    [Fact]
    public void AutoNeverStartsOnASubtitleTheServerCannotShow()
    {
        // Android 461240c6d: an embedded track with no codec (an unrecognised S_TEXT/WEBVTT) is refused by the
        // server. Auto starts on the external SRT instead, and the list shows the embedded track disabled.
        var movie = Item("m") with { EffectiveSubtitleLanguage = "en", EffectiveSubtitleMode = "always" };
        movie.Versions[0].SubtitleTracks = [new() { Language = "eng" }, new() { Language = "eng", Codec = "srt", External = true }];
        Assert.Equal(0, PlaybackSummaryValues.SubtitleLaunchIndex(movie, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: 0));

        var options = PlaybackFormatting.SelectorOptions(PlaybackSelectorKind.Subtitles, movie, PlaybackSelection.Auto);
        var unplayable = Assert.Single(options, option => !option.IsEnabled);
        Assert.Equal(1, unplayable.TrackIndex);
        Assert.Equal(PlaybackFormatting.UnsupportedSubtitleFormat, unplayable.Detail);

        // The only track, or one matching the remembered signature, is still never picked; an external track
        // without a codec still plays.
        movie.Versions[0].SubtitleTracks = [new() { Language = "eng" }];
        Assert.Equal(-1, PlaybackSummaryValues.SubtitleLaunchIndex(movie, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: 0));
        Assert.False(PlaybackFormatting.IsUnplayableSubtitle(new() { External = true }));
        Assert.True(PlaybackFormatting.IsUnplayableSubtitle(new() { Codec = " " }));
    }

    [Fact]
    public void LaunchIndexSendsWhatTheSubtitlesValueShows()
    {
        // Auto preview "English · SRT" travels as its combined index: an absent V3 index would mean Off.
        var movie = Item("m") with { EffectiveSubtitleLanguage = "en", EffectiveSubtitleMode = "always" };
        Assert.Equal("Auto · English · SRT", PlaybackSummaryValues.For(movie, automaticAudioResolutionKnown: true,
            automaticAudioTrackOrdinal: 0).Subtitles);
        Assert.Equal(0, PlaybackSummaryValues.SubtitleLaunchIndex(movie, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: 0));

        // Combined space: externals first, so the embedded English track after one external is index 1.
        var mixed = movie with { };
        mixed.Versions[0].SubtitleTracks = [new() { Language = "spa", Codec = "subrip", External = true }, new() { Language = "eng", Codec = "ass" }];
        Assert.Equal(1, PlaybackSummaryValues.SubtitleLaunchIndex(mixed, automaticAudioResolutionKnown: true, automaticAudioTrackOrdinal: 0));

        // "Auto · None" is a decision too; an explicit pick passes through; unknown audio stays silent.
        var off = Item("m") with { EffectiveSubtitleMode = "off" };
        Assert.Equal(-1, PlaybackSummaryValues.SubtitleLaunchIndex(off, automaticAudioResolutionKnown: true));
        Assert.Equal(-1, PlaybackSummaryValues.SubtitleLaunchIndex(off, selectedAudioTrackIndex: 0));
        Assert.Equal(3, PlaybackSummaryValues.SubtitleLaunchIndex(off, selectedSubtitleTrackIndex: 3));
        Assert.Null(PlaybackSummaryValues.SubtitleLaunchIndex(movie));
        Assert.Null(PlaybackSummaryValues.SubtitleLaunchIndex(null, automaticAudioResolutionKnown: true));
    }

    [Fact]
    public void ProfileSubtitleFallbackIsUsedWhenTheServerDoesNotSupplyEffectiveFields()
    {
        var movie = Item("m");
        Assert.Equal("Auto · None", new PlaybackSummaryState().Update(movie, automaticAudioResolutionKnown: true,
            automaticAudioTrackOrdinal: 0, subtitleAutoContext: new("en", "auto", true)).Subtitles);
    }

    [Fact]
    public void MissingVersionRendersSkeletonsButMissingMetadataUsesAuto()
    {
        Assert.Equal(PlaybackSummaryValues.Empty, PlaybackSummaryValues.For(null));
        Assert.Equal(PlaybackSummaryValues.Empty, PlaybackSummaryValues.For(Item("m") with { Versions = [] }));
        Assert.Equal(new PlaybackSummaryValues("Auto", "Auto", "Auto"), PlaybackSummaryValues.For(Item("m") with { Versions = [new FileVersion()] }));
    }

    [Theory]
    [InlineData("series")]
    [InlineData("season")]
    public void ContainerReadoutUsesOnlyThePlayEpisodesIdentityCheckedDetail(string type)
    {
        var container = Item("s", type);
        var state = new PlaybackSummaryState();
        Assert.Equal(PlaybackSummaryValues.Empty, state.Update(container));
        Assert.Equal(PlaybackSummaryValues.Empty, state.Update(container, "e1", Item("e2", "episode")));
        Assert.Equal(PlaybackSummaryValues.For(Item("e1")), state.Update(container, "e1", Item("e1", "episode")));
    }

    [Fact]
    public void NextUpRetainsSettledValuesUntilLoadingEndsAndNeverLeaksAcrossTitles()
    {
        var state = new PlaybackSummaryState();
        var series = Item("s", "series");
        Assert.Equal(PlaybackSummaryValues.Empty, state.Update(series, "e1", transitioning: true));
        var first = state.Update(series, "e1", Item("e1"));
        Assert.Equal(first, state.Update(series, "e2", transitioning: true));
        var second = Item("e2") with { Versions = [new FileVersion { Resolution = "1080p" }] };
        Assert.Equal(first, state.Update(series, "e2", second, transitioning: true));
        Assert.Equal("Auto · 1080P", state.Update(series, "e2", second).Version);
        Assert.Equal(PlaybackSummaryValues.Empty, state.Update(series, "e3"));
        Assert.Equal(PlaybackSummaryValues.Empty, state.Update(Item("other", "series"), transitioning: true));
        Assert.Equal(PlaybackSummaryValues.For(Item("movie")), state.Update(Item("movie"), transitioning: true));
    }

    [Fact]
    public void UpNextStartsOnTheSubtitleDetailWouldShowForAuto()
    {
        var caps = new ClientAudioCapabilities(["eac3"]);
        // The series' saved choice (the player just saved it) comes back as the episode's effective subtitle.
        var saved = Item("e2", "episode") with { EffectiveSubtitleLanguage = "en", EffectiveSubtitleMode = "always" };
        Assert.Equal(0, PlaybackLaunchTracks.ForAuto(saved, "en", caps, null).SubtitleIndex);
        // No saved choice: the profile's subtitle settings decide, as on Detail.
        Assert.Equal(0, PlaybackLaunchTracks.ForAuto(Item("e2", "episode"), "en", caps, new("en", "always")).SubtitleIndex);
        // A saved Off wins over the profile, and nothing at all is "Auto · None": both start Off explicitly.
        var off = Item("e2", "episode") with { EffectiveSubtitleMode = "off" };
        Assert.Equal(-1, PlaybackLaunchTracks.ForAuto(off, "en", caps, new("en", "always")).SubtitleIndex);
        Assert.Equal(-1, PlaybackLaunchTracks.ForAuto(Item("e2", "episode"), "en", caps, null).SubtitleIndex);
        // Audio is left to the server (it resolves an omitted track from the saved preference); unknown audio policy
        // leaves the subtitle unresolved, as Detail's value does.
        Assert.Null(PlaybackLaunchTracks.ForAuto(saved, "en", caps, null).AudioIndex);
        Assert.Null(PlaybackLaunchTracks.ForAuto(saved, "en", null, null).SubtitleIndex);
    }

    [Fact]
    public void AnExtraStartsOnItsFileWithTheSubtitleTheSettingsResolveTo()
    {
        var caps = new ClientAudioCapabilities(["eac3"]);
        var extra = Item("extra", "extra");
        var file = TrailerLaunch.Selection(extra, new ExtraPlayback("extra", "file"))!;
        // No subtitle index at all is what a start without subtitles sends.
        Assert.Null(file.SubtitleIndex);
        Assert.Equal(new PlaybackSelection("file", SubtitleIndex: 0),
            PlaybackLaunchTracks.For(extra, file, "en", caps, new("en", "always")));
        Assert.Equal(new PlaybackSelection("file", SubtitleIndex: -1), PlaybackLaunchTracks.For(extra, file, "en", caps, null));
    }

    [Fact]
    public void AStartKeepsThePagesPicksAndResolvesOnlyAnAutoSubtitle()
    {
        var caps = new ClientAudioCapabilities(["eac3"]);
        var picked = new PlaybackSelection("file", AudioIndex: 0, SubtitleIndex: -1, EditionId: "cut");
        Assert.Equal(picked, PlaybackLaunchTracks.For(Item("movie"), picked, "en", caps, new("en", "always")));
        Assert.Equal(picked with { SubtitleIndex = 0 },
            PlaybackLaunchTracks.For(Item("movie"), picked with { SubtitleIndex = null }, "en", caps, new("en", "always")));

        // "Subtitles for foreign audio only" follows the audio that will play: a pick for the series the server hasn't
        // answered with yet decides it, and an extra, which starts without that pick, isn't changed by it.
        var episode = Item("e1", "episode");
        episode = episode with
        {
            Versions = [new FileVersion
            {
                FileId = "file",
                AudioTracks = [new AudioTrack { Language = "eng", Codec = "eac3" }, new AudioTrack { Language = "jpn", Codec = "eac3" }],
                SubtitleTracks = [new VersionSubtitleTrack { Language = "eng", Codec = "subrip" }],
            }],
        };
        var foreign = new SubtitleAutoContext("en", "auto");
        var japanese = new PendingSeriesAudioChoice(PlaybackTrackChoices.Audio(episode.Versions[0], 1));
        Assert.Equal(-1, PlaybackLaunchTracks.For(episode, PlaybackSelection.Auto, "en", caps, foreign).SubtitleIndex);
        Assert.Equal(0, PlaybackLaunchTracks.For(episode, PlaybackSelection.Auto, "en", caps, foreign, japanese).SubtitleIndex);
    }

    private static ItemDetail Item(string id, string type = "movie") =>
        new(id, type, "Title", null, null, null, null, null, [], null, [], [], null, [], null, id, null, null, new(false, false, false), [])
        {
            Versions =
            [
                new FileVersion
                {
                    FileId = "file", Resolution = "2160p", Hdr = true,
                    AudioTracks = [new AudioTrack { Language = "eng", Codec = "eac3", Layout = "5.1" }],
                    SubtitleTracks = [new VersionSubtitleTrack { Language = "eng", Codec = "subrip" }],
                },
            ],
        };
}
