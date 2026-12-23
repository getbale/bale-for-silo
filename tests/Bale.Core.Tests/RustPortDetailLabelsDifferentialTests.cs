using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Original = Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed Detail page labels, menus and Auto subtitle (slice 26) against the C#
/// originals in <c>Reference/PlaybackLabelsReference*.cs</c> and <c>PlaybackSummaryReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortDetailLabelsDifferentialTests
{
    private static readonly string?[] Resolutions =
    [
        null, "", " ", "4K", "4k hdr", "2160p", " UHD ", "8K", "4320p", "1080p", "1080i", "FHD", "720p", "HD", "576i", "480p", "SD",
        "1440p", "qhd", "weird ß ı ſ", "İ", "\u00a0", "𐐨é",
    ];

    private static readonly string?[] VideoCodecs =
        [null, "", "\t", "hevc", "H265", "x265", "av1", "AV1 Main", "avc1", "h264", "mpeg2video", "vp9", "dvh1.08", "dvhe", "ſß", "İ"];

    private static readonly string?[] Ranges =
        [null, "", "SDR", "HDR10", "hlg", "HDR10+", "DOVI", "Dolby Vision", "DV", "pq/dv", "advanced", " dv ", "xdvx", "bt\u0130dv"];

    // Without PCM, which C# wrote as the file has it ("PCM_S16LE").
    private static readonly string?[] AudioCodecs =
    [
        null, "", " ", "eac3", "E-AC-3", "ec-3", "ac3", "AC-3", "aac_lc", "mp3", "truehd", "dts-hd ma", "FLAC", "opus", "adpcm_ms", "ſ", "ß",
    ];

    private static readonly string?[] Layouts =
        [null, "", "  ", "5.1(side)", "7.1", "Stereo", "mono", " Quad ", "Atmos", "7.1 ATMOS", "Dolby atmos", "5.1.2 atmos", "İ"];

    private static readonly string?[] Languages =
    [
        null, "", " ", "und", "UND", "und-US", "iv", "en", "eng", "ENG", " en-US ", "en_GB", "EN -x", "fr", "fre", "fra-CA", "es", "spa", "es-419", "es_419",
        "zh-Hans", "zh-Hant", "chi", "zho", "ces", "cze", "cs", "gre", "ell", "pt-BR", "por", "nob", "nb", "no", "qaa", "zz", "xx-yy", "a", "-x",
        "English", "french", "BRAZILIAN portuguese", "portuguese-BR", "portuguese", "ñandú x", "日本語", "ɐbcd", "ſomething", "ǆabc", "😀😀", "😀", "\uffffabc", "e\u0301abc",
        "mis", "mul", "zxx", "fil", "\u212aor", "İng",
    ];

    // Titles both rules read alike: Rust's newer one keeps the rest of a title that names a codec (audio_title.rs).
    private static readonly string?[] AudioTitles =
        [null, "", " ", "Commentary", "English", "Dolby AC-3 5.1", "DTS", "a/52", "Auto: odd", " Director ", "cc", "VTT", "FLÁC", "日本語"];

    private static readonly string?[] SubtitleTitles =
    [
        null, "", " ", "English", "english", "eng", "SDH", "cc", "CC\n", "Forced", "Subtitles", "Hearing Impaired", "English (SDH)", "English [CC]",
        "Closed Captions", "hearing-impaired xx", "Latin American", "Spanish (LATIN American)", "Spanish", "Signs & Songs", "Signs FORCED", "movie.en.SRT", "x.idx",
        "srt", "SubRip", "webvtt", "pgs", "ass", "access", "ſdh", "cc\u212a", "cc\u0131", "sdh_x", "é-cc-é", "ecce", "日本語字幕", "١cc", "Ⅷcc", "½ cc", "😀cc",
        "1234567890123456789012345678", "12345678901234567890123456789", "😀😀😀😀😀😀😀😀😀😀😀😀😀😀", "😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀", "Auto - x", "Track 2", "İ", "FRANÇAIS", "français",
    ];

    private static readonly string?[] SubtitleCodecs =
    [
        null, "", " ", "srt", "SRT", "subrip", "ass", "ssa", "vtt", "webvtt", "mov_text", "movtext", "tx3g", "hdmv_pgs_subtitle", "pgs", "dvd_subtitle",
        "dvdsub", "vobsub", "dvb_subtitle", "dvb_teletext", "eia_608", "x-ſ",
    ];

    private static readonly string?[] Modes = [null, "", " ", "auto", "AUTO", " off ", "off", "always", "foreign", "Always"];
    private static readonly string?[] Sources = [null, "", "external", " External", "embedded", "EMBEDDED", "x"];
    private static readonly string?[] EditionKeys = [null, null, "", "imax", "directors_cut", "theatrical", "standard"];
    private static readonly long?[] Sizes =
    [
        null, -1, 0, 1, 49_999, 50_000, 1_250_000, 1_350_000, 2_250_000, 999_949_999, 999_950_000, 999_999_999, 1_000_000_000, 1_005_000_000,
        1_125_000_000, 1_375_000_000, 2_625_000_000, 4_875_000_000, 99_995_000_000, long.MaxValue,
    ];

    private static T Pick<T>(Random random, IReadOnlyList<T> values) => values[random.Next(values.Count)];
    private static bool? Flag(Random random) => random.Next(4) switch { 0 => null, 1 => true, _ => false };
    private static List<T>? Tracks<T>(Random random, int most, Func<Random, T> next) =>
        random.Next(8) == 0 ? null : Enumerable.Range(0, random.Next(most + 1)).Select(_ => next(random)).ToList();

    private static VideoTrack Video(Random random) => new()
    {
        Codec = Pick(random, VideoCodecs), Height = Pick(random, new long?[] { null, 0, -5, 480, 719, 720, 1080, 1600, 2159, 2160, 4320 }),
        VideoRange = Pick(random, Ranges), VideoRangeType = Pick(random, Ranges), Hdr10Plus = Flag(random),
        DvProfile = random.Next(6) == 0 ? 8 : null, DolbyVision = random.Next(6) == 0 ? "x" : null,
    };

    private static AudioTrack Audio(Random random) => new()
    {
        Language = Pick(random, Languages), Codec = Pick(random, AudioCodecs), Layout = Pick(random, Layouts), Title = Pick(random, AudioTitles),
        Channels = Pick(random, new long?[] { null, 0, 1, 2, 3, 6, 8, 12 }), Default = Flag(random),
    };

    // Small pools half the time, so that tracks often share a language, a title and a codec.
    private static VersionSubtitleTrack Subtitle(Random random)
    {
        var usual = random.Next(2) == 0;
        return new()
        {
            Language = usual ? Pick(random, ["en", "eng", "es-419", "es", "fr"]) : Pick(random, Languages),
            Title = usual ? Pick(random, [null, "SDH", "Latin American", "Spanish (LATIN American)"]) : Pick(random, SubtitleTitles),
            EmbeddedTitle = random.Next(3) == 0 ? Pick(random, SubtitleTitles) : null,
            Codec = usual ? Pick(random, ["srt", "subrip", "pgs"]) : Pick(random, SubtitleCodecs),
            External = Flag(random), Forced = Flag(random), Default = Flag(random), HearingImpaired = random.Next(5) == 0 ? true : Flag(random),
        };
    }

    private static FileVersion Version(Random random, int id) => new()
    {
        FileId = random.Next(12) == 0 ? null : $"f{id}", Resolution = Pick(random, Resolutions), CodecVideo = Pick(random, VideoCodecs),
        CodecAudio = Pick(random, AudioCodecs), Container = Pick(random, [null, "", "mkv", " mp4 ", "ſß"]),
        FileSize = random.Next(2) == 0 ? Pick(random, Sizes) : random.NextInt64(random.Next(2) == 0 ? 2_000_000_000 : 100_000_000_000),
        Hdr = Flag(random), EditionKey = Pick(random, EditionKeys),
        EffectiveAudioTrackIndex = Pick(random, new long?[] { null, null, -1, 0, 1, 2, 9, long.MaxValue }),
        VideoTracks = Tracks(random, 2, Video), AudioTracks = Tracks(random, 4, Audio), SubtitleTracks = Tracks(random, 7, Subtitle),
    };

    private static WatchSubtitleSignature? Signature(Random random, IReadOnlyList<FileVersion> versions)
    {
        if (random.Next(3) == 0) return null;
        var tracks = versions.SelectMany(version => version.SubtitleTracks ?? []).ToArray();
        if (tracks.Length == 0 || random.Next(3) == 0)
        {
            return new()
            {
                Source = Pick(random, Sources), Language = Pick(random, Languages), Codec = Pick(random, SubtitleCodecs),
                Label = Pick(random, SubtitleTitles), Forced = Flag(random), HearingImpaired = Flag(random),
            };
        }
        // A saved choice of a track that is there, sometimes with one thing changed.
        var track = Pick(random, tracks);
        return new()
        {
            Source = track.External == true ? "External" : " embedded", Language = random.Next(4) == 0 ? Pick(random, Languages) : track.Language,
            Codec = track.Codec, Label = random.Next(3) == 0 ? null : track.Title, Forced = random.Next(5) == 0 ? Flag(random) : track.Forced,
            HearingImpaired = Original.PlaybackFormatting.IsHearingImpaired(track),
        };
    }

    private static SubtitleAutoContext? Context(Random random, IReadOnlyList<FileVersion> versions) => random.Next(4) == 0 ? null
        : new(Language(random), Pick(random, Modes), random.Next(2) == 0, Language(random), Signature(random, versions));

    private static string? Language(Random random) => random.Next(2) == 0 ? Pick(random, ["en", "es", "fre"]) : Pick(random, Languages);

    private static ItemDetail Detail(Random random)
    {
        var versions = Enumerable.Range(0, random.Next(5)).Select(i => Version(random, i)).ToArray();
        return new ItemDetail("item", "movie", "t", null, null, null, null, null, [], null, [], [], null, [], null, "item", null, null,
            new(false, false, false), [])
        {
            Versions = versions,
            LastFileId = random.Next(3) == 0 ? "f1" : null, LastEditionKey = random.Next(4) == 0 ? Pick(random, EditionKeys) : null,
            PlaybackPositionSeconds = random.Next(2) == 0 ? 10 : null,
            PlaybackVariants = random.Next(4) != 0 ? [] : versions.Select(version => new PlaybackVariant
            {
                EditionKey = version.EditionKey,
                Parts = [new PlaybackVariantPart { Versions = [new FileVersion { FileId = version.FileId }] }],
            }).ToArray(),
            EffectiveSubtitleLanguage = random.Next(2) == 0 ? null : Language(random),
            EffectiveSubtitleMode = random.Next(2) == 0 ? null : Pick(random, Modes), EffectiveShowForcedSubtitles = Flag(random),
            EffectiveSubtitleTrackSignature = random.Next(2) == 0 ? null : Signature(random, versions),
        };
    }

    private static int? Index(Random random) => Pick(random, new int?[] { null, null, -1, 0, 1, 2, 3, 4, 99, -7 });

    private static PlaybackSelection Selection(Random random) => new(Pick(random, [null, null, "f0", "f1", "f3", "missing"]),
        Index(random), Index(random), Pick(random, [null, null, "", "imax", "theatrical", "none"]));

    private static (string?, string?, string?, string?, string?, string?) Values(PlaybackSummaryValues v) =>
        (v.Version, v.Audio, v.Subtitles, v.EditorialAudio, v.EditorialSubtitles, v.EditorialQuality);

    private static (string?, string?, string?, string?, string?, string?) Values(Original.PlaybackSummaryValues v) =>
        (v.Version, v.Audio, v.Subtitles, v.EditorialAudio, v.EditorialSubtitles, v.EditorialQuality);

    [Fact]
    public void VersionLabelsMatch()
    {
        var random = new Random(26);
        var seen = new HashSet<string?>();
        for (var i = 0; i < 4000; i++)
        {
            var version = Version(random, i);
            var compact = Original.PlaybackFormatting.VersionCompactLabel(version);
            Assert.Equal(compact, PlaybackFormatting.VersionCompactLabel(version));
            Assert.Equal(Original.PlaybackFormatting.VersionShortLabel(version), PlaybackFormatting.VersionShortLabel(version));
            Assert.Equal(Original.PlaybackFormatting.VersionDetailLabel(version), PlaybackFormatting.VersionDetailLabel(version));
            Assert.Equal(Original.LayoutV2Editorial.Quality(version), BaleCoreDetailLabels.Version(version).Quality);
            seen.UnionWith(compact.Split(" · "));
            seen.Add(Original.LayoutV2Editorial.Quality(version));
        }
        Assert.Superset(new HashSet<string?> { "8K", "4K", "1080P", "720P", "576I", "Auto", "DV", "HDR", "HD", null }, seen);
    }

    [Fact]
    public void FileSizesRoundAsDotnetDoes()
    {
        var random = new Random(2605);
        var sizes = Enumerable.Range(0, 2000).Select(i => random.NextInt64(1, i % 2 == 0 ? 1_000_000_000 : 200_000_000_000))
            // Every half step: the ties and their neighbours.
            .Concat(Enumerable.Range(0, 400).SelectMany(i => new[] { -1L, 0, 1 }.SelectMany(near =>
                new[] { 50_000L + i * 100_000 + near, 1_005_000_000L + i * 10_000_000 + near })));
        foreach (var size in sizes)
        {
            var version = new FileVersion { FileSize = size };
            Assert.Equal(Original.PlaybackFormatting.VersionDetailLabel(version), PlaybackFormatting.VersionDetailLabel(version));
        }
    }

    [Fact]
    public void TrackValuesMatch()
    {
        var random = new Random(2601);
        for (var i = 0; i < 4000; i++)
        {
            var version = random.Next(40) == 0 ? null : Version(random, i);
            var (selected, automatic) = (Index(random), Index(random));
            Assert.Equal(Original.PlaybackFormatting.AudioValueLabel(version, selected, automatic),
                PlaybackFormatting.AudioValueLabel(version, selected, automatic));
            Assert.Equal(Original.PlaybackFormatting.ResolvedAudioLanguage(version, selected, automatic),
                PlaybackFormatting.ResolvedAudioLanguage(version, selected, automatic));
            var context = Context(random, version is null ? [] : [version]);
            Assert.Equal(Original.PlaybackFormatting.SubtitleValueLabel(version, selected, context),
                PlaybackFormatting.SubtitleValueLabel(version, selected, context));
            Assert.Equal(Original.PlaybackFormatting.SubtitleLaunchIndex(version, context), PlaybackFormatting.SubtitleLaunchIndex(version, context));
            var tracks = version?.SubtitleTracks ?? [];
            Assert.Equal(Original.PlaybackFormatting.CombinedSubtitleSelectionIndexes(tracks), PlaybackFormatting.CombinedSubtitleSelectionIndexes(tracks));
            if (context is not null)
                Assert.Equal(Original.PlaybackFormatting.AutoResolvedSubtitleOrdinal(tracks, context), PlaybackFormatting.AutoResolvedSubtitleOrdinal(tracks, context));
        }
    }

    [Fact]
    public void EveryLanguageAndTitlePairMatches()
    {
        foreach (var language in Languages)
        {
            foreach (var title in SubtitleTitles)
            {
                var version = new FileVersion
                {
                    SubtitleTracks = [new() { Language = language, Title = title, Codec = "subrip", Forced = title?.Length % 2 == 0 }],
                };
                Assert.Equal(Original.PlaybackFormatting.SubtitleValueLabel(version), PlaybackFormatting.SubtitleValueLabel(version));
            }
            foreach (var title in AudioTitles)
            {
                var version = new FileVersion { AudioTracks = [new() { Language = language, Title = title }] };
                Assert.Equal(Original.PlaybackFormatting.AudioValueLabel(version), PlaybackFormatting.AudioValueLabel(version));
            }
        }
    }

    private static string Show(IEnumerable<PlaybackSelectorOption> options) => string.Join('\n', options);

    [Fact]
    public void MenusMatch()
    {
        var random = new Random(2602);
        var (disabled, editions, closed) = (0, 0, 0);
        for (var i = 0; i < 2500; i++)
        {
            var detail = Detail(random);
            var selection = Selection(random);
            var states = PlaybackFormatting.SelectorStates(detail, selection);
            foreach (var kind in Enum.GetValues<PlaybackSelectorKind>())
            {
                var expected = Original.PlaybackFormatting.SelectorOptions(kind, detail, selection);
                var open = Original.PlaybackFormatting.SelectorIsInteractive(kind, detail, selection);
                Assert.Equal(Show(expected), Show(PlaybackFormatting.SelectorOptions(kind, detail, selection)));
                Assert.Equal(open, PlaybackFormatting.SelectorIsInteractive(kind, detail, selection));
                Assert.Equal(open, states.CanOpen(kind));
                Assert.Equal(open ? expected : null, PlaybackFormatting.InteractiveSelectorOptions(kind, detail, selection));
                disabled += expected.Count(option => !option.IsEnabled);
                if (kind == PlaybackSelectorKind.Edition && open) editions++;
                if (!open) closed++;
            }
            // What the "…" menu read before SelectorStates.
            var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
            Assert.Equal(version is null ? null
                : PlaybackEditions.Current(PlaybackEditions.For(detail.Versions, detail.PlaybackVariants), version)?.Label, states.EditionLabel);
        }
        Assert.True(disabled > 100 && editions > 100 && closed > 100, $"{disabled} {editions} {closed}");
        Assert.Equal(PlaybackSelectorStates.None, PlaybackFormatting.SelectorStates(null, PlaybackSelection.Auto));
    }

    [Fact]
    public void SummariesAndLaunchIndexesMatch()
    {
        var random = new Random(2603);
        var launches = new HashSet<int?>();
        for (var i = 0; i < 5000; i++)
        {
            var detail = random.Next(50) == 0 ? null : Detail(random);
            var selection = Selection(random);
            var subtitle = random.Next(2) == 0 ? null : selection.SubtitleIndex;
            var quality = Pick(random, [null, null, "auto", "original", "1080p", "720p", "x"]);
            var known = random.Next(3) != 0;
            var automatic = Index(random);
            var context = Context(random, detail?.Versions ?? []);
            Assert.Equal(
                Values(Original.PlaybackSummaryValues.For(detail, selection.FileId, selection.AudioIndex, subtitle, quality, known, automatic,
                    context, selection.EditionId)),
                Values(PlaybackSummaryValues.For(detail, selection.FileId, selection.AudioIndex, subtitle, quality, known, automatic,
                    context, selection.EditionId)));
            var launch = Original.PlaybackSummaryValues.SubtitleLaunchIndex(detail, selection.FileId, selection.AudioIndex, subtitle, quality,
                known, automatic, context, selection.EditionId);
            Assert.Equal(launch, PlaybackSummaryValues.SubtitleLaunchIndex(detail, selection.FileId, selection.AudioIndex, subtitle, quality,
                known, automatic, context, selection.EditionId));
            if (subtitle is null) launches.Add(launch);
        }
        Assert.Superset(new HashSet<int?> { null, -1, 0, 1, 2, 3, 4 }, launches);
    }

    [Fact]
    public void VersionPicksCarryTheSameSubtitle()
    {
        var random = new Random(2604);
        var moved = 0;
        for (var i = 0; i < 6000; i++)
        {
            var previous = random.Next(30) == 0 ? null : Version(random, random.Next(3));
            var next = random.Next(30) == 0 ? null : Version(random, random.Next(3));
            var index = Index(random);
            var expected = Original.PlaybackFormatting.SubtitleIndexAfterVersionPick(index, previous, next);
            Assert.Equal(expected, PlaybackFormatting.SubtitleIndexAfterVersionPick(index, previous, next));
            if (index >= 0 && expected is not null && previous?.FileId != next?.FileId) moved++;
        }
        Assert.True(moved > 100, $"{moved}");
    }

    /// <summary>One language throughout, so that the title, the format and a blank title over an embedded one decide.</summary>
    [Fact]
    public void VersionPicksAmongOneLanguagesTracksMatch()
    {
        var random = new Random(2605);
        var sameFormat = 0;
        VersionSubtitleTrack Track() => new()
        {
            Language = "en", Codec = Pick(random, ["srt", "subrip", "pgs", "hdmv_pgs_subtitle", "ass"]),
            Title = Pick(random, [null, "", " ", "English", "English SDH"]), EmbeddedTitle = Pick(random, [null, "", "Forced", "SDH", "English"]),
        };
        for (var i = 0; i < 3000; i++)
        {
            var previous = new FileVersion { FileId = "a", SubtitleTracks = [Track()] };
            var next = new FileVersion { FileId = "b", SubtitleTracks = [Track(), Track(), Track(), Track()] };
            var expected = Original.PlaybackFormatting.SubtitleIndexAfterVersionPick(0, previous, next);
            Assert.Equal(expected, PlaybackFormatting.SubtitleIndexAfterVersionPick(0, previous, next));
            if (expected is > 0 and var index && next.SubtitleTracks[index].Codec == previous.SubtitleTracks[0].Codec) sameFormat++;
        }
        Assert.True(sameFormat > 300, $"{sameFormat}");
    }

    [Fact]
    public void LandingLinesMatch()
    {
        foreach (var resolution in Resolutions)
            foreach (var channels in Layouts)
                foreach (var credit in new[] { null, " ", "Directed by É" })
                    Assert.Equal(Original.DetailsLine.Landing(credit, resolution, channels), DetailsLine.Landing(credit, resolution, channels));
    }

    [Fact]
    public void WholeStringsUpperCaseAsDotnetDoes()
    {
        // Every character in one line each way, so one failing code point is named.
        var all = new StringBuilder();
        for (var c = 1; c <= 0x10FFFF; c++) if (c is < 0xD800 or > 0xDFFF) all.Append(char.ConvertFromUtf32(c));
        var text = all.ToString();
        var actual = BaleCoreNative.Call("dotnet.upper", text, BaleCoreJson.Default.String, BaleCoreJson.Default.String);
        var expected = text.ToUpperInvariant();
        Assert.Equal(expected.Length, actual.Length);
        var wrong = Enumerable.Range(0, text.Length).Where(i => expected[i] != actual[i]).Select(i => $"{(int)text[i]:x4}").ToArray();
        Assert.True(wrong.Length == 0, string.Join(" ", wrong.Take(40)));
    }
}
