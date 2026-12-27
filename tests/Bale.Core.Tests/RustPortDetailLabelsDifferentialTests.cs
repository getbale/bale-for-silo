using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using ReferenceDisplay = Bale.Core.Tests.Reference.DetailLabels.ReferenceDisplay;
using Original = Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the labels of a title's files, the rows of their tracks and the Auto subtitle (slice 26) with the
/// C# originals in <c>Reference/PlaybackLabelsReference*.cs</c> and <c>PlaybackSummaryReference.cs</c> (docs/rust-port.md), as the
/// player and bale-cli get them. What only a title's page shows of them is tested in native/bale-core/src/formatting and
/// title_choice.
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
        "zh-Hans", "zh-Hant", "zh-CN", "chi-TW", "zh_Hant_HK", "pt-PT", "chi", "zho", "ces", "cze", "cs", "gre", "ell", "pt-BR", "por", "nob", "nb", "no", "qaa", "zz", "xx-yy", "a", "-x",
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
            Language = usual ? Pick(random, ["en", "eng", "es-419", "es", "fr", "es-ES"]) : Pick(random, Languages),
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

    private static string? Language(Random random) => random.Next(2) == 0 ? Pick(random, ["en", "es", "fre"]) : Pick(random, Languages);

    private static CatalogItemDetail Film(Random random)
    {
        var versions = Enumerable.Range(0, random.Next(5)).Select(i => Version(random, i)).ToList();
        return new()
        {
            ContentId = "item", Type = "movie", Title = "t", Versions = versions,
            UserData = new()
            {
                LastFileId = random.Next(3) == 0 ? "f1" : null, LastEditionKey = random.Next(4) == 0 ? Pick(random, EditionKeys) : null,
                PositionSeconds = random.Next(2) == 0 ? 10 : null,
            },
            PlaybackVariants = random.Next(4) != 0 ? null : versions.Select(version => new PlaybackVariant
            {
                EditionKey = version.EditionKey,
                Parts = [new PlaybackVariantPart { Versions = [new FileVersion { FileId = version.FileId }] }],
            }).ToList(),
            EffectiveSubtitleLanguage = random.Next(2) == 0 ? null : Language(random),
            EffectiveSubtitleMode = random.Next(2) == 0 ? null : Pick(random, Modes), EffectiveShowForcedSubtitles = Flag(random),
            EffectiveSubtitleTrackSignature = random.Next(2) == 0 ? null : Signature(random, versions),
        };
    }

    private static AutoTracks Viewer(Random random) => new(Language(random),
        random.Next(4) == 0 ? null : new(Language(random), Pick(random, Modes), random.Next(2) == 0),
        new(Pick(random, new string[][] { [], ["aac"], ["aac", "ac3", "eac3"], ["truehd", "dts", "flac"] })));

    private static DisplayVersionMatch? Display(Random random) => random.Next(3) == 0 ? null
        : new(Pick(random, [720, 1080, 2160]), Pick(random, new string[][] { [], ["h264"], ["h264", "hevc", "av1"] })
            .Select(codec => new VideoDecodeCapability(codec, "test", [], [], [], null, null, null, null, Hardware: true)).ToArray());

    private static int? Index(Random random) => Pick(random, new int?[] { null, null, -1, 0, 1, 2, 3, 4, 99, -7 });

    /// <summary>The film as Rust and the C# rules have read it.</summary>
    private static ItemDetail Read(CatalogItemDetail film) => TitleFilesReference.Read(TitleTestSupport.Json(film), "https://silo.example");

    private static ItemDetail FilmOf(params IEnumerable<FileVersion> files) =>
        Read(new() { ContentId = "item", Type = "movie", Title = "t", Versions = [.. files] });

    [Fact]
    public void VersionLabelsMatch()
    {
        var random = new Random(26);
        var seen = new HashSet<string>();
        for (var i = 0; i < 500; i++)
        {
            var film = FilmOf(Enumerable.Range(0, 4).Select(place =>
            {
                var version = Version(random, place);
                version.FileId = $"f{place}";
                return version;
            }));
            Assert.Equal(Original.TitleListingReference.Lines(film), film.Files.Describe());
            foreach (var version in film.Versions) seen.UnionWith(Original.PlaybackFormatting.VersionCompactLabel(version).Split(" · "));
        }
        Assert.Superset(new HashSet<string> { "8K", "4K", "1080P", "720P", "576I", "Auto", "DV", "HDR" }, seen);
    }

    [Fact]
    public void FileSizesRoundAsDotnetDoes()
    {
        var random = new Random(2605);
        var sizes = Enumerable.Range(0, 2000).Select(i => random.NextInt64(1, i % 2 == 0 ? 1_000_000_000 : 200_000_000_000))
            // Every half step: the ties and their neighbours.
            .Concat(Enumerable.Range(0, 400).SelectMany(i => new[] { -1L, 0, 1 }.SelectMany(near =>
                new[] { 50_000L + i * 100_000 + near, 1_005_000_000L + i * 10_000_000 + near })));
        var film = FilmOf(sizes.Select((size, place) => new FileVersion { FileId = $"f{place}", FileSize = size }));
        Assert.Equal(film.Versions.Select(Original.TitleListingReference.File), film.Files.Describe());
    }

    [Fact]
    public void TrackRowsMatch()
    {
        var random = new Random(2601);
        var (rows, disabled) = (0, 0);
        for (var i = 0; i < 1500; i++)
        {
            var film = FilmOf(Version(random, i));
            foreach (var row in CompareTracks(film, new(film.Versions[0].FileId, Index(random), Index(random) ?? -1)))
            {
                rows++;
                if (!row.IsEnabled) disabled++;
            }
        }
        Assert.True(rows > 5000 && disabled > 100, $"{rows} {disabled}");
    }

    [Fact]
    public void EveryLanguageAndTitlePairMatches()
    {
        foreach (var language in Languages)
        {
            var film = FilmOf(new FileVersion
            {
                FileId = "f", AudioTracks = AudioTitles.Select(title => new AudioTrack { Language = language, Title = title }).ToList(),
                SubtitleTracks = SubtitleTitles.Select(title => new VersionSubtitleTrack
                {
                    Language = language, Title = title, Codec = "subrip", Forced = title?.Length % 2 == 0,
                }).ToList(),
            });
            for (var track = 0; track < SubtitleTitles.Length; track++) CompareTracks(film, new("f", track, track));
        }
    }

    /// <summary>The rows of both kinds, as the player shows them: without Auto, and Off in the words of a player that runs.</summary>
    private static List<PlaybackSelectorOption> CompareTracks(ItemDetail film, PlaybackSelection playing)
    {
        List<PlaybackSelectorOption> all = [];
        foreach (var kind in new[] { PlaybackSelectorKind.Audio, PlaybackSelectorKind.Subtitles })
        {
            var expected = Original.PlaybackFormatting.SelectorOptions(kind, film, playing).Where(row => row.TrackIndex is not null)
                .Select(row => row.TrackIndex == -1 ? row with { Detail = "No subtitles" } : row).ToArray();
            Assert.Equal(expected, film.Files.Tracks(kind, playing));
            all.AddRange(expected);
        }
        return all;
    }

    /// <summary>Films that have been watched or not, for all kinds of viewers and displays: the file, its tracks and its place.</summary>
    [Fact]
    public void RandomStartsMatch()
    {
        var random = new Random(2602);
        var over = 0;
        var launches = new HashSet<int?>();
        for (var i = 0; i < 3500; i++)
        {
            var film = Read(Film(random));
            // A page shows its values before the viewer's settings are read, too.
            var auto = random.Next(4) == 0 ? null : Viewer(random);
            var display = Display(random);
            var file = random.Next(2) == 0 ? null : Pick(random, ["f0", "f1", "f3", "missing"]);
            ReferenceDisplay.Match = display;
            try
            {
                var picks = film.Versions.Any(version => version.FileId == file) ? new(file) : PlaybackSelection.Auto;
                var expected = Original.PlaybackLaunchTracks.For(film, picks, auto?.AudioLanguage, auto?.Audio, auto?.Subtitles);
                var startsOver = Original.PlaybackLaunchTracks.StartOverrideFor(film, picks) is not null;
                Assert.Equal(new PlaybackLaunch(expected.FileId, expected.EditionId, expected.AudioIndex, expected.SubtitleIndex, startsOver), Launch(film.Files, auto, display, file));
                launches.Add(expected.SubtitleIndex);
                over += startsOver ? 1 : 0;
            }
            finally
            {
                ReferenceDisplay.Match = null;
            }
        }
        Assert.True(over > 100, $"{over}");
        Assert.Superset(new HashSet<int?> { null, -1, 0, 1, 2, 3, 4 }, launches);
    }

    /// <summary><see cref="TitleFiles.Launch"/> on this display instead of the app's, which other tests read at the same time.</summary>
    private static PlaybackLaunch Launch(TitleFiles files, AutoTracks? auto, DisplayVersionMatch? display, string? file) => files.Ask("launch", writer =>
    {
        writer.WriteStartObject("viewer");
        if (display is null) writer.WriteNull("match");
        else writer.Record("match", display, BaleCoreJson.Default.DisplayVersionMatch);
        if (auto is null) writer.WriteNull("auto");
        else writer.Record("auto", auto, AutoTracksJson.Default.AutoTracks);
        writer.WriteEndObject();
        writer.Text("file", file);
    }, BaleCoreJson.Default.PlaybackLaunch);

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
