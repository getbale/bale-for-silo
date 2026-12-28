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
