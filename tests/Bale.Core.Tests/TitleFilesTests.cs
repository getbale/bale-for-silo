using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using ConsoleEvidence = Bale.Core.Playback.ConsoleEvidence;
using Original = Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// A title's files as Rust reads them (native/bale-core/src/catalog/wire/files.rs) against the generated client on random
/// answers: whatever a server sends, the player and its start hear the same about every file.
/// </summary>
public sealed class TitleFilesTests
{
    private static readonly DeviceCapabilities SdrTv = ConsoleEvidence.Default with
    {
        DisplayHdrEvidence = "exact", OriginalDynamicRangeMappingSupported = true,
    };

    /// <summary>Titles that both have read: the C# rules find the generated client's files on them, and the handle asks Rust.</summary>
    private static IEnumerable<(TitleFilesGenerator Answers, ItemDetail Before, TitleFiles Files)> Titles(int from, int count)
    {
        for (var seed = from; seed < from + count; seed++)
        {
            var answers = new TitleFilesGenerator(new Random(seed));
            var title = TitleFilesReference.Read(answers.Title().ToJsonString(), "https://silo.example");
            yield return (answers, title, title.Files);
        }
    }

    private static string?[] FileIds(ItemDetail title) => [.. title.Versions.Select(version => version.FileId), "missing", null];

    [Fact]
    public void ThePlayerReadsTheSameOfAFile()
    {
        var (known, chapters, tracks, markers) = (0, 0, 0, 0);
        foreach (var (_, before, files) in Titles(0, 1500))
        {
            foreach (var id in FileIds(before))
            {
                var version = before.Versions.FirstOrDefault(version => version.FileId == id);
                var played = files.Played(id);
                Assert.Equal(version is null, played is null);
                Assert.Equal((version?.Chapters ?? []).Select(chapter => new PlayedChapter(chapter.StartSeconds, chapter.Title, chapter.ThumbnailUrl)), played?.Chapters ?? []);
                Assert.Equal((version?.AudioTracks ?? []).Select(track => new PlayedAudioTrack(track.Language, track.Codec, track.Channels)), played?.AudioTracks ?? []);
                Assert.Equal(version?.VideoTracks?.Count ?? 0, played?.VideoTrackCount ?? 0);

                var expected = MarkerTimeline.Resolve(null, Range(version?.Intro), Range(version?.Credits), Range(version?.Recap), Range(version?.Preview));
                var actual = files.Markers(id);
                foreach (var kind in Enum.GetValues<MarkerKind>()) Assert.Equal(expected.Ranges(kind), actual.Ranges(kind));

                if (version is null) continue;
                known++;
                chapters += played!.Chapters.Length;
                tracks += played.AudioTracks.Length;
                if (!expected.IsEmpty) markers++;
            }
        }
        Assert.True(known > 3000 && chapters > 2000 && tracks > 4000 && markers > 1000, $"{known} {chapters} {tracks} {markers}");

        static MarkerRange? Range(Marker? marker) => marker is { Start: { } start, End: { } end } ? new(start, end) : null;
    }

    /// <summary>
    /// The page's rows as the player showed them until now: without Auto, and Off in the words of a player that runs.
    /// </summary>
    [Fact]
    public void TheRunningPlayersRowsAreTheSame()
    {
        var rows = 0;
        foreach (var (answers, before, files) in Titles(10_000, 1500))
        {
            var playing = new PlaybackSelection(answers.Pick(FileIds(before)), answers.Pick(new int?[] { null, 0, 1, 2, 5 }), answers.Pick(new[] { -1, 0, 1, 2, 7 }));
            foreach (var kind in new[] { PlaybackSelectorKind.Audio, PlaybackSelectorKind.Subtitles })
            {
                var expected = Original.DetailLabels.PlaybackFormatting.SelectorOptions(kind, before, playing).Where(option => option.TrackIndex is not null)
                    .Select(option => option.TrackIndex == -1 ? option with { Detail = "No subtitles" } : option).ToArray();
                Assert.Equal(expected, files.Tracks(kind, playing));
                rows += expected.Length;
            }
        }
        Assert.True(rows > 5000, $"{rows}");
    }

    [Fact]
    public void AStartNamesTheSameFileAndSaysTheSameOfItsRange()
    {
        var (named, managed, gone, none) = (0, 0, 0, 0);
        foreach (var (answers, before, files) in Titles(20_000, 2000))
        {
            var picks = new PlaybackSelection(answers.Chance(60) ? null : answers.Pick(FileIds(before)),
                EditionId: answers.Pick(new[] { null, null, "", "extended", "theatrical", "missing" }));
            var file = Original.DetailLabels.PlaybackFormatting.SelectDisplayVersion(before, picks);
            var start = files.Start(picks, SdrTv);
            if (picks.FileId is not null && before.Versions.All(version => version.FileId != picks.FileId))
            {
                Assert.Equal("picked_file_gone", start.Refused);
                gone++;
                continue;
            }
            Assert.Equal(file is null ? "nothing_playable" : null, start.Refused);
            Assert.Equal(file?.FileId, start.FileId);
            Assert.Equal(file is not null && Original.ConsoleToneMapPolicy.CanManage(file, SdrTv), start.ManagesDynamicRange);
            named += file is null ? 0 : 1;
            managed += start.ManagesDynamicRange ? 1 : 0;
            none += file is null ? 1 : 0;
        }
        Assert.True(named > 1000 && managed > 100 && gone > 100 && none > 100, $"{named} {managed} {gone} {none}");
    }

    /// <summary>
    /// A card's Play and Up Next leave everything to Auto. An extra names its file, and a file the title no longer lists leaves
    /// that to Auto too (TvVideoPlaybackStarter.kt resolveTvPlaybackStartSelection).
    /// </summary>
    [Fact]
    public void AStartThatNoPageChoseHasTheSameFileAndTracks()
    {
        var (named, gone, subtitles, unknown, over) = (0, 0, 0, 0, 0);
        foreach (var (answers, before, files) in Titles(30_000, 2000))
        {
            var auto = answers.Chance(20) ? null : new AutoTracks(answers.Pick(TitleFilesGenerator.Languages),
                answers.Chance(20) ? null : new(answers.Pick(TitleFilesGenerator.Languages), answers.Pick(new[] { null, "auto", "always", "off" })),
                new(answers.Pick(new string[][] { [], ["aac", "eac3"], ["truehd"] })));
            var file = answers.Chance(50) ? null : answers.Pick(FileIds(before));
            var isListed = file is not null && before.Versions.Any(version => version.FileId == file);
            var expected = Original.DetailLabels.PlaybackLaunchTracks.For(before, isListed ? new(file) : PlaybackSelection.Auto,
                auto?.AudioLanguage, auto?.Audio, auto?.Subtitles);
            Assert.Equal(expected, files.Launch(auto, file));
            // What a card's Play says goes by this (PlayLabel): the saved point may be another edition's.
            var startsOver = Original.DetailLabels.PlaybackLaunchTracks.StartOverrideFor(before, PlaybackSelection.Auto) is not null;
            Assert.Equal(startsOver, files.StartsOver);
            over += startsOver ? 1 : 0;
            named += isListed ? 1 : 0;
            gone += file is not null && !isListed ? 1 : 0;
            subtitles += expected.SubtitleIndex >= 0 ? 1 : 0;
            unknown += auto is null ? 1 : 0;
        }
        Assert.True(named > 300 && gone > 100 && subtitles > 100 && unknown > 100 && over > 50, $"{named} {gone} {subtitles} {unknown} {over}");
    }

    [Fact]
    public void TheLinesOfBaleCliAreTheSame()
    {
        var lines = 0;
        foreach (var (_, before, files) in Titles(40_000, 1500))
        {
            var expected = Original.DetailLabels.TitleListingReference.Lines(before).ToArray();
            Assert.Equal(expected, files.Describe());
            lines += expected.Length;
        }
        Assert.True(lines > 20_000, $"{lines}");
    }
}
