using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions.Serialization;
using static Bale.Core.Tests.TitleTestSupport;
using Original = Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed track preference logic against the C# originals in
/// <c>Reference/TrackPreferencesReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortTrackPreferencesDifferentialTests
{
    private static readonly string?[] Languages =
    [
        null, "", "  ", "und", "UND", "en", "eng", "ENG", "en-US", "en_GB", "pt-BR", "pt-PT", "por",
        "jpn", "ja", "fre", "fra", "zh-Hans", "zh_Hant", "English", "Japanese", "French", "Spanish",
        "Portuguese", "German", "Klingon", "es-419", " a1 ",
    ];

    private static readonly string?[] AudioCodecs = [null, "", "  ", "aac", "ac3", "eac3", "truehd", "dts", "unknown", "UNKNOWN", "flac"];
    private static readonly string?[] SubtitleCodecs = [null, "", "  ", "subrip", "ass", "pgs", "webvtt", "SRT", "mov_text"];
    private static readonly string?[] Layouts = [null, "", "stereo", "5.1", "7.1", "mono", " 5.1 "];
    // Titles that the labels of both rules read alike (RustPortDetailLabelsDifferentialTests).
    private static readonly string?[] AudioTitles = [null, "", "  ", "Director's Mix", "Commentary", "Isolated Score", "Original", "Japanese"];
    private static readonly string?[] SubtitleTitles =
    [
        null, "", "  ", "English", "English SDH", "English [CC]", "Closed Caption", "Hearing-Impaired",
        "Hearing Impaired", "Access", "Forced", "Spanish (Latin American)", "cc", "SDH",
    ];
    private static readonly string?[] ItemTypes = [null, "", "movie", "episode", "series", "video"];
    private static readonly string?[] FileIds = [null, "", "  ", "file-1", "file-2", "42"];

    /// <summary>What a title's page saves for every track that it offers.</summary>
    [Fact]
    public void PlaybackTrackChoicesMatchesReferenceOnRandomInputs()
    {
        var rng = new Random(20261206);
        for (var i = 0; i < 400; i++)
        {
            var title = NextTitle(rng);
            // The page is opened by a name, and a file is picked by one of its own.
            if (string.IsNullOrWhiteSpace(title.ContentId)) title.ContentId = "movie-2";
            for (var place = 0; place < title.Versions!.Count; place++) title.Versions[place].FileId = $"file-{place}";
            using var film = new FilmPageTwin(title);
            Assert.Equal(ReferencePlaybackTrackChoices.OwnerId(film.Page.Film), film.Page.Owner);
            // Only these have tracks of their own to save.
            var saves = title.Type is "movie" or "episode";
            foreach (var version in title.Versions)
            {
                film.Pick(PlaybackSelectorKind.Version, new(string.Empty, string.Empty, false, FileId: version.FileId));
                Assert.Equal(saves, film.Pick(PlaybackSelectorKind.Audio, Track(null)));
                for (var track = 0; track < version.AudioTracks?.Count; track++)
                    Assert.Equal(saves, film.Pick(PlaybackSelectorKind.Audio, Track(track)));
                Assert.Equal(saves, film.Pick(PlaybackSelectorKind.Subtitles, Track(null)));
                foreach (var track in Original.PlaybackFormatting.CombinedSubtitleSelectionIndexes(version.SubtitleTracks ?? []).Append(-1))
                    Assert.Equal(saves, film.Pick(PlaybackSelectorKind.Subtitles, Track(track)));
            }
        }
    }

    /// <summary>
    /// Auto takes the track most like the one just picked, in a file that has others, until the server has it. The page names that
    /// track. Which of two that look alike it is, and what a choice without a signature or with a place no file has gives, only
    /// Rust's own tests can say (native/bale-core/src/track_preferences/tests/series_audio.rs).
    /// </summary>
    [Fact]
    public void ResolveAudioOrdinalMatchesReferenceOnRandomInputs()
    {
        var rng = new Random(20261207);
        var followed = 0;
        for (var i = 0; i < 800; i++)
        {
            var tracks = Enumerable.Range(0, rng.Next(1, 8)).Select(_ => NextAudioTrack(rng)).ToList();
            // The other file has some of the same tracks at other places, some of them in another codec or layout.
            var others = Enumerable.Range(0, rng.Next(8)).Select(_ => rng.Next(3) == 0 ? NextAudioTrack(rng) : LikeOneOf(rng, tracks)).ToList();
            CatalogItemDetail episode = new()
            {
                ContentId = "ep-1", Type = "episode", SeriesId = "show-1",
                Versions =
                [
                    new() { FileId = "file-1", EditionKey = "theatrical", AudioTracks = tracks },
                    new() { FileId = "file-2", EditionKey = "extended", AudioTracks = others },
                ],
            };
            using var film = new FilmPageTwin(episode);
            film.GoBy(new(Pick(rng, Languages), null, new(["aac", "ac3"])));
            var editions = film.Page.Menu(PlaybackSelectorKind.Edition)!;
            film.Pick(PlaybackSelectorKind.Edition, editions[1]);
            var before = film.CompareChoice().Values.Audio;
            film.Pick(PlaybackSelectorKind.Edition, editions[0]);
            film.Pick(PlaybackSelectorKind.Audio, Track(rng.Next(tracks.Count)));
            film.Pick(PlaybackSelectorKind.Edition, editions[1]);
            if (film.CompareChoice().Values.Audio != before) followed++;
        }
        Assert.True(followed > 100, $"{followed}");
    }

    [Fact]
    public void PlayerTrackPreferencesMatchesReferenceOnRandomStreams()
    {
        var rng = new Random(20261208);
        for (var run = 0; run < 200; run++)
        {
            var detail = TitleFilesReference.Read(Json(NextTitle(rng)), "https://silo.example");
            var rust = new PlayerTrackPreferences();
            var reference = new ReferencePlayerTrackPreferences();
            var activePicks = new List<PlayerTrackPick>();
            PlayerTrackChoiceReturn? rustReturn = null;
            PlayerTrackChoiceReturn? refReturn = null;

            for (var step = 0; step < 30; step++)
            {
                var action = rng.Next(100);
                if (action < 40)
                {
                    var pick = NextPick(rng);
                    activePicks.Add(pick);
                    rust.Picked(pick);
                    reference.Picked(pick);
                }
                else if (action < 55 && activePicks.Count > 0)
                {
                    var pick = rng.Next(3) == 0
                        ? NextPick(rng) // distinct instance, not ReferenceEquals
                        : activePicks[rng.Next(activePicks.Count)];
                    rust.Refused(pick);
                    reference.Refused(pick);
                }
                else if (action < 65)
                {
                    rust.Clear();
                    reference.Clear();
                }
                else
                {
                    var plan = NextPlan(rng, detail);
                    var requestedFileId = Pick(rng, FileIds);

                    Assert.Equal(ReferencePlayerTrackPreferences.OwnerId(detail), PlayerTrackPreferences.OwnerId(detail));
                    var probePick = NextPick(rng);
                    Assert.Equal(
                        ReferencePlayerTrackPreferences.Plays(probePick, plan, requestedFileId),
                        PlayerTrackPreferences.Plays(probePick, plan, requestedFileId));
                    AssertWriteEqual(
                        ReferencePlayerTrackPreferences.WriteFor(detail, plan, probePick, requestedFileId),
                        PlayerTrackPreferences.WriteFor(detail, plan, probePick, requestedFileId));

                    var expectedPlayed = reference.Settle(detail, plan, requestedFileId);
                    var actualPlayed = rust.Settle(detail, plan, requestedFileId);
                    Assert.Equal(expectedPlayed.Count, actualPlayed.Count);
                    for (var k = 0; k < expectedPlayed.Count; k++)
                    {
                        Assert.Equal(expectedPlayed[k].Kind, actualPlayed[k].Kind);
                        AssertWriteEqual(expectedPlayed[k].Write, actualPlayed[k].Write);
                        if (expectedPlayed[k].Write is { } expWrite && actualPlayed[k].Write is { } actWrite)
                        {
                            refReturn = ReferencePlayerTrackPreferences.ChoiceReturnWith(refReturn, expWrite);
                            rustReturn = PlayerTrackChoiceReturn.With(rustReturn, actWrite);
                            Assert.Equal(refReturn, rustReturn);
                        }
                    }
                }

                Assert.Equal(reference.Waiting, rust.Waiting);
            }
        }
    }

    private static CatalogItemDetail NextTitle(Random rng)
    {
        var versionCount = rng.Next(0, 3);
        var versions = new List<FileVersion>(versionCount);
        for (var v = 0; v < versionCount; v++)
        {
            var audioCount = rng.Next(0, 5);
            var audio = new List<AudioTrack>(audioCount);
            for (var a = 0; a < audioCount; a++) audio.Add(NextAudioTrack(rng));

            var subCount = rng.Next(0, 5);
            var subs = new List<VersionSubtitleTrack>(subCount);
            for (var s = 0; s < subCount; s++)
            {
                subs.Add(new VersionSubtitleTrack
                {
                    Language = Pick(rng, Languages),
                    Codec = Pick(rng, SubtitleCodecs),
                    Title = Pick(rng, SubtitleTitles),
                    External = rng.Next(3) == 0,
                    Forced = rng.Next(4) == 0,
                    HearingImpaired = rng.Next(4) == 0,
                    Index = rng.Next(4) == 0 ? null : rng.Next(0, 5),
                });
            }

            versions.Add(new FileVersion
            {
                FileId = Pick(rng, FileIds),
                AudioTracks = rng.Next(10) == 0 ? null : audio,
                SubtitleTracks = rng.Next(10) == 0 ? null : subs,
            });
        }

        string?[] seriesIds = [null, "", "  ", "show-1", "show-2"];
        string[] contentIds = ["", "  ", "movie-1", "ep-1"];
        return new()
        {
            ContentId = contentIds[rng.Next(contentIds.Length)],
            Type = Pick(rng, ItemTypes) ?? "movie",
            SeriesId = seriesIds[rng.Next(seriesIds.Length)],
            Versions = versions,
        };
    }

    private static AudioTrack NextAudioTrack(Random rng) => new()
    {
        Language = Pick(rng, Languages),
        Codec = Pick(rng, AudioCodecs),
        Layout = Pick(rng, Layouts),
        Title = Pick(rng, AudioTitles),
        EmbeddedTitle = Pick(rng, AudioTitles),
        Channels = rng.Next(5) switch { 0 => null, 1 => 0, 2 => -1, 3 => 2, _ => 6 },
    };

    private static AudioTrack LikeOneOf(Random rng, List<AudioTrack> tracks)
    {
        var track = tracks[rng.Next(tracks.Count)];
        return new()
        {
            Language = track.Language, Title = track.Title, EmbeddedTitle = track.EmbeddedTitle, Channels = track.Channels,
            Codec = rng.Next(3) == 0 ? Pick(rng, AudioCodecs) : track.Codec, Layout = rng.Next(4) == 0 ? Pick(rng, Layouts) : track.Layout,
        };
    }

    private static PlayerTrackPick NextPick(Random rng)
    {
        var kind = rng.Next(2) == 0 ? PlayerTrackKind.Audio : PlayerTrackKind.Subtitle;
        var index = rng.Next(-2, 5);
        var fileId = Pick(rng, FileIds) ?? "file-1";
        return new PlayerTrackPick(kind, index, fileId);
    }

    private static PlaybackPlan NextPlan(Random rng, ItemDetail detail)
    {
        var fileId = Pick(rng, FileIds);
        var subIndex = rng.Next(-1, 5);
        var subId = rng.Next(3) == 0 ? null : $"file:{fileId ?? "file-1"}:subtitle:{subIndex}";
        var audioIndex = rng.Next(-1, 5);
        var audioId = rng.Next(3) == 0 ? null : $"file:{fileId ?? "file-1"}:audio:{audioIndex}";

        var invCount = rng.Next(0, 4);
        var inventory = new List<SubtitleInventoryItem>(invCount);
        string?[] sources = [null, "", "embedded", "EMBEDDED", "external", " External ", "downloaded"];
        for (var i = 0; i < invCount; i++)
        {
            inventory.Add(new SubtitleInventoryItem
            {
                Source = Pick(rng, sources),
                StreamIndex = rng.Next(4) == 0 ? null : rng.Next(0, 5),
                CombinedIndex = rng.Next(4) == 0 ? null : rng.Next(-1, 5),
                TrackId = rng.Next(2) == 0 ? subId : $"file:{fileId ?? "file-1"}:subtitle:{i}",
                Language = Pick(rng, Languages),
                Codec = Pick(rng, SubtitleCodecs),
            });
        }

        return new PlaybackPlan
        {
            EffectiveMediaFileId = Pick(rng, FileIds),
            Source = rng.Next(4) == 0 ? null : new PlaybackSource { MediaFileId = fileId },
            SelectedTracks = rng.Next(5) == 0 ? null : new SelectedTracks
            {
                Audio = rng.Next(3) == 0 ? null : new TrackIdentity { Id = audioId, Index = audioIndex },
                Subtitle = rng.Next(3) == 0 ? null : new TrackIdentity { Id = subId, Index = subIndex },
            },
            Subtitle = rng.Next(4) == 0 ? null : new SubtitleDecision { Inventory = inventory },
        };
    }

    private static T Pick<T>(Random rng, T[] values) => values[rng.Next(values.Length)];

    /// <param name="index">Null: back to Auto.</param>
    private static PlaybackSelectorOption Track(int? index) => new(string.Empty, string.Empty, false, TrackIndex: index);

    private static void AssertAudioUpdateEqual(AudioPreferenceUpdate? expected, AudioPreferenceUpdate? actual)
    {
        if (expected is null || actual is null)
        {
            Assert.Equal(expected is null, actual is null);
            return;
        }
        Assert.Equal(expected.AudioTrackIndex, actual.AudioTrackIndex);
        Assert.Equal(expected.AudioLanguage, actual.AudioLanguage);
        if (expected.TrackSignature is null || actual.TrackSignature is null)
        {
            Assert.Equal(expected.TrackSignature is null, actual.TrackSignature is null);
            return;
        }
        Assert.Equal(expected.TrackSignature.Language, actual.TrackSignature.Language);
        Assert.Equal(expected.TrackSignature.Title, actual.TrackSignature.Title);
        Assert.Equal(expected.TrackSignature.EmbeddedTitle, actual.TrackSignature.EmbeddedTitle);
        Assert.Equal(expected.TrackSignature.Codec, actual.TrackSignature.Codec);
        Assert.Equal(expected.TrackSignature.Layout, actual.TrackSignature.Layout);
        Assert.Equal(expected.TrackSignature.Channels, actual.TrackSignature.Channels);
    }

    private static void AssertSubtitleUpdateEqual(SubtitlePreferenceUpdate? expected, SubtitlePreferenceUpdate? actual)
    {
        if (expected is null || actual is null)
        {
            Assert.Equal(expected is null, actual is null);
            return;
        }
        Assert.Equal(expected.SubtitleLanguage, actual.SubtitleLanguage);
        Assert.Equal(expected.SubtitleTrackIndex, actual.SubtitleTrackIndex);
        Assert.Equal(expected.SubtitleMode, actual.SubtitleMode);
        Assert.Equal(expected.ShowForcedSubtitles, actual.ShowForcedSubtitles);
        if (expected.TrackSignature is null || actual.TrackSignature is null)
        {
            Assert.Equal(expected.TrackSignature is null, actual.TrackSignature is null);
            return;
        }
        Assert.Equal(expected.TrackSignature.Source, actual.TrackSignature.Source);
        Assert.Equal(expected.TrackSignature.Language, actual.TrackSignature.Language);
        Assert.Equal(expected.TrackSignature.Codec, actual.TrackSignature.Codec);
        Assert.Equal(expected.TrackSignature.Label, actual.TrackSignature.Label);
        Assert.Equal(expected.TrackSignature.Forced, actual.TrackSignature.Forced);
        Assert.Equal(expected.TrackSignature.HearingImpaired, actual.TrackSignature.HearingImpaired);
    }

    private static void AssertWriteEqual(ReferenceTrackWrite? expected, PlayerTrackPreferenceWrite? actual)
    {
        if (expected is null || actual is null)
        {
            Assert.Equal(expected is null, actual is null);
            return;
        }
        Assert.Equal(expected.OwnerId, actual.OwnerId);
        Assert.Equal(expected.Kind, actual.Kind);
        if (expected.Audio is { } audio) AssertAudioUpdateEqual(audio, AudioBody(actual));
        else AssertSubtitleUpdateEqual(expected.Subtitle, SubtitleBody(actual));
        // It is sent as it is, so it holds what the generated client wrote and no value more.
        using var written = JsonDocument.Parse(Json((IParsable?)expected.Audio ?? expected.Subtitle!));
        Assert.True(JsonElement.DeepEquals(written.RootElement, actual.Body));
    }
}
