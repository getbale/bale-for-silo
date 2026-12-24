using System.Globalization;
using System.Reflection;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Original = Bale.Core.Tests.Reference.Stats;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed playback stats and Options Info facts (slice 25) against the C# originals in
/// <c>Reference/PlaybackStatsReference.cs</c> and <c>PlaybackOptionsInfoReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortPlaybackStatsDifferentialTests
{
    private const string Secret = "https://example.invalid/video?st=secret";

    // U+0130, ſ, ß, combining marks, surrogate pairs, lone surrogates and other whitespace.
    private static readonly string?[] Odd =
    [
        null, "", " ", "\u00a0\u2003", "\u0130x", "ſt", "ßa", "e\u0301", "𐐨é", "\ud83d\ude00 b", "\ud83d", "a\ude00", "b\ud83d...", "\ud83dx\udc00\udfff",
        "\udbfe\udc3d", " two  words\n", "a\u0000b", "İDTSı", "\uffff",
    ];

    private static readonly string?[] VideoCodecs =
    [
        "hevc", " HEVC ", "h265", "hvc1.2.4", "hev1", "h264", "avc", "avc1", "avc3", "avc1.640029", "video/avc", "video/", "/", ".", "a/b/VC1", "av1", "av01",
        "av01.0.08M.10", "vp9", "vp09.00", "vp90", "vp8", "vp08", "mpeg2", "mpeg2video", "mpg2", "mpeg4", "mp4v.20", "mp4v", "vc1", "wvc1",
        "dvhe.05.06", "dvh1", "dvav", "theora.x", "st=secret",
    ];

    private static readonly string?[] AudioCodecs =
    [
        "eac3", "E-AC-3", "ec-3", "ac3", "AC-3 x", "aac", "aac_lc", "mp4a", "mp3", "truehd", "TrueHD Atmos", "dts", "DTS-HD MA", "dca", "flac", "opus", "vorbis",
        "pcm_s16le", "PCM", "alac", "ac3aac", "a=b",
    ];

    private static readonly string?[] Deliveries =
    [
        null, "", " ", "original_http", "ORIGINAL_HTTP", " original_http ", "progressive", "Progressive", "server_remux_progressive", "server_remux_hls",
        "Server_Remux_HLS", "server_transcode_hls", "SERVER_TRANSCODE_HLS", "hls", "HLS", "x_hls", "x_HLS", "some_REMUX_way", "other_way", Secret, "\u0130_hls",
    ];

    private static readonly string?[] Reasons =
    [
        null, "", " ", "validated_original_playback", "client_managed_dynamic_range", "CLIENT_managed_dynamic_range", " client_managed_dynamic_range ",
        "client_dv8_base_layer", "client_dv7_to_dv81", "client_dv7_to_hdr10", "Client_DV7_to_hdr10", "container_normalization", "audio_adaptation",
        "hls_audio_adaptation", "hls_packaging_required", "subtitle_burn_in_required", "evidence_insufficient_for_direct", "quality_auto_source",
        "quality_original", "quality_fixed_rung", " Quality_Device_Limit ", "quality_bandwidth_limit", "quality_bandwidth_cap", "Some_new_Reason",
        "caf\u00e9", "a\nb", Secret, new string('a', 160), new string('a', 161), " " + new string('b', 160) + "\t",
    ];

    private static readonly string?[] Containers =
        [null, "", "matroska", "MKV", " mkv ", "mpegts", "mpeg-ts", "TS", "quicktime", "mov", "mp4", "M4v", "avi", "WebM", "matroska,webm", Secret];

    private static readonly string?[] Ranges =
        [null, "", "sdr", "SDR", "hdr10", "HDR10_plus", "hdr10+", "hlg", "dolby_vision", "DV", " dv ", "Weird Range", "hdr=10"];

    private static readonly long?[] Counts =
    [
        null, long.MinValue, -1000, -1, 0, 1, 2, 3, 6, 7, 8, 9, 10, 999, 1000, 1001, 999_999, 1_000_000, 1_049_999, 1_050_000, 1_250_000,
        999_949_999, long.MaxValue / 1000, long.MaxValue / 1000 + 1, long.MaxValue,
    ];

    private static readonly double?[] Doubles =
    [
        null, double.NaN, double.PositiveInfinity, double.NegativeInfinity, 0, -0.0, -0.04, -0.05, -1.5, 0.0004, 0.0005, 0.00049999, 0.05, 0.15, 0.25, 0.35, 0.95, 1,
        1.0005, 1.001, 1.0010001, 0.999, 1.25, 1.0015, 2.0005, 2.5, 23.976, 23.9765, 24000 / 1001.0, 29.97, 59.9405, 60, 1e15, 1e16, 123456789012.3456, 9.9995,
        1e21, 1.7976931348623157e308, 5e-324,
    ];

    private static readonly long?[] Heights = [null, -1, 0, 1, 480, 576, 699, 700, 720, 999, 1000, 1080, 1999, 2000, 2160, long.MaxValue, long.MinValue];

    private static T Pick<T>(Random random, IReadOnlyList<T> values) => values[random.Next(values.Count)];

    private static string? Text(Random random, IReadOnlyList<string?> usual) => random.Next(5) == 0 ? Pick(random, Odd) : Pick(random, usual);

    private static long? Count(Random random) => random.Next(3) == 0 ? random.NextInt64(200_000_000) : Pick(random, Counts);

    private static double? Number(Random random) => random.Next(3) switch
    {
        0 => Math.Round(random.NextDouble() * 200, random.Next(1, 6)),
        1 => random.Next(200_000) / 2000.0,
        _ => Pick(random, Doubles),
    };

    private static PlaybackPlan Plan(Random random) => new()
    {
        Delivery = Text(random, Deliveries),
        DecisionReason = Text(random, Reasons),
        RequestedMediaFileId = Pick(random, FileIds),
        EffectiveMediaFileId = Pick(random, FileIds),
        Stream = random.Next(3) == 0 ? null : new StreamV3 { Protocol = Text(random, [null, "hls", "HLS", " hls", "http"]), Url = Secret },
        Source = random.Next(6) == 0 ? null : new PlaybackSource
        {
            Container = Text(random, Containers), VideoCodec = Text(random, VideoCodecs), AudioCodec = Text(random, AudioCodecs),
            VideoProfile = Text(random, [null, "Main 10", "high 4:2:2", " profile 1 "]), DynamicRange = Text(random, Ranges),
            BitDepth = Pick(random, Counts), Width = Pick(random, Heights), Height = Pick(random, Heights), AudioChannels = Pick(random, Counts),
            FrameRate = Number(random), DolbyVisionProfile = Pick(random, new long?[] { null, 5, 7, 7, 8 }), BitrateKbps = 1,
        },
        EffectiveRecipe = random.Next(3) == 0 ? null : new EffectiveRecipe
        {
            VideoCodec = Text(random, VideoCodecs), AudioCodec = Text(random, AudioCodecs), DynamicRange = Text(random, Ranges),
            AudioChannels = Pick(random, Counts), Height = Pick(random, Heights), BitrateKbps = Pick(random, Counts), FrameRate = Number(random),
        },
        DegradationWarnings = random.Next(3) == 0 ? null
            : [.. Enumerable.Range(0, random.Next(4)).Select(_ => new DegradationWarning { Code = Text(random, Reasons) })],
        Transformations = random.Next(3) == 0 ? null
            : [.. Enumerable.Range(0, random.Next(3)).Select(_ => new Transformation
            {
                Name = Text(random, ["client_dv7_to_hdr10", "Client_dv7_to_hdr10", "x"]), Executor = Text(random, ["client", "server", "Client"]),
            })],
    };

    private static readonly string?[] FileIds = [null, "", " ", "1", "1", " 2 ", "2", "3", "missing", "\u00a03"];

    private static FileVersion Version(Random random) => new()
    {
        FileId = Pick(random, [null, "1", "2", "3", " 2 "]),
        Resolution = Pick(random, [null, "", "4K", "2160p", "1080p", "576i", "Auto", "weird ß", Secret, new string('x', 36), new string('x', 40), new string('x', 41)]),
        CodecVideo = Pick(random, ["hevc", "dvhe.05", "h264", null]),
        Hdr = Pick(random, new bool?[] { null, false, true }),
        VideoTracks = random.Next(2) == 0 ? null
            : [new VideoTrack { Height = Pick(random, new long?[] { null, 0, 800 }), VideoRangeType = Pick(random, [null, "HDR10", "DOVI", "SDR"]) }],
    };

    private static AudioTrack? Playing(Random random) => random.Next(2) == 0 ? null
        : new() { Codec = Text(random, AudioCodecs), Channels = Pick(random, Counts), Title = Secret };

    private static PlaybackSmoothnessSnapshot? Smoothness(Random random) => random.Next(3) == 0 ? null
        : new(1, random.Next(3) == 0 ? null : random.Next(5000) / 2.0, random.Next(4) == 0 ? null : random.Next(100) / 7.0,
            Pick(random, Counts) ?? 4, 1.5, 0.5, 1, 0.1, 1, 0.2, random.Next(9000) / 7.0, random.Next(9000) / 7.0);

    private static PlaybackStats Stats(Random random) => new()
    {
        BackendDisplayName = Text(random, ["Bale Engine", null]), BackendRoute = Text(random, ["Bale HLS", null]),
        PlayMethod = Text(random, ["Direct play", null]), Container = Text(random, ["MKV", null]),
        Notes = [.. Enumerable.Range(0, random.Next(4)).Select(_ => Text(random, ["container not supported", " spaced ", "İx", "ǆ"])!)],
        Subtitles = Text(random, ["Off", " English ", null]), PlaybackRate = Number(random),
        Phase = random.Next(5) == 0 ? null : (PlaybackStatsPhase)random.Next(-1, 9),
        EstimatedBandwidthBps = Count(random), DroppedFrames = Count(random), Smoothness = Smoothness(random),
        Delivery = Text(random, ["Server Remux", null]), VideoDecoderName = Text(random, ["FFmpeg software", null]),
        AudioDecoderName = Text(random, ["Bale TrueHD", null]), VideoCodec = Text(random, VideoCodecs), Resolution = Text(random, ["3840×2160", null]),
        FrameRate = Number(random), HdrMode = Text(random, ["SDR", "HDR10"]), AudioCodec = Text(random, AudioCodecs), AudioChannelCount = Count(random),
        Source = Text(random, [" mkv · hevc ", null]), MediaBitrateBps = Count(random),
        BufferingCount = Pick(random, [0, 0, 1, 3, -1, int.MaxValue]), BufferingSeconds = Number(random) ?? 0,
    };

    private static readonly PropertyInfo[] StatsProperties = typeof(PlaybackStats).GetProperties(BindingFlags.Public | BindingFlags.Instance);

    /// <summary>The same readings as the original record, so a property added later is not forgotten here.</summary>
    private static Original.PlaybackStats Old(PlaybackStats stats)
    {
        var old = new Original.PlaybackStats();
        foreach (var property in StatsProperties)
            typeof(Original.PlaybackStats).GetProperty(property.Name)!.SetValue(old, property.GetValue(stats));
        return old;
    }

    private static string Show(IEnumerable<(string Label, string Value)> rows) => string.Join('\n', rows.Select(row => $"{row.Label}|{row.Value}"));

    private static string Show(IEnumerable<PlaybackStatsSection> sections) =>
        string.Join("\n--\n", sections.Select(section => $"{section.Id}|{section.Title}\n{Show(section.Rows)}"));

    [Fact]
    public void ViewsMatch()
    {
        var random = new Random(25);
        var full = 0;
        for (var i = 0; i < 4000; i++)
        {
            var stats = Stats(random);
            var old = Old(stats);
            Assert.Equal(Show(old.OfficialSections()), Show(stats.OfficialSections()));
            Assert.Equal(Show(old.HudRows()), Show(stats.HudRows()));
            var display = random.Next(4) == 0 ? null
                : new PlaybackStatsDisplay(Text(random, ["2160p"]), Text(random, ["HDR10"]), Text(random, [null, "x"]), Text(random, ["FFmpeg"]), Count(random));
            var (expected, actual) = (old.ShelfPages(display), stats.ShelfPages(display));
            Assert.Equal(expected.Select(Show), actual.Select(Show));
            if (actual.Count == 3) full++;
        }
        Assert.True(full > 1000);
    }

    [Fact]
    public void PlanFactsMatch()
    {
        var random = new Random(2501);
        var decisions = new HashSet<string?>();
        for (var i = 0; i < 8000; i++)
        {
            var plan = Plan(random);
            var versions = random.Next(5) == 0 ? null : Enumerable.Range(0, random.Next(5)).Select(_ => Version(random)).ToArray();
            var files = versions is null ? null : TitleTestSupport.Files(versions);
            var isHls = Pick(random, new bool?[] { null, null, false, true });
            var expected = Original.PlaybackStats.FromPlan(plan, isHls, versions);
            var actual = PlaybackStats.FromPlan(plan, isHls, files);
            foreach (var property in StatsProperties)
            {
                var old = typeof(Original.PlaybackStats).GetProperty(property.Name)!.GetValue(expected);
                if (property.Name == nameof(PlaybackStats.Notes)) Assert.Equal(expected.Notes, actual.Notes);
                else Assert.True(Equals(old, property.GetValue(actual)), $"{property.Name}: {old} / {property.GetValue(actual)}");
            }
            Assert.Equal(Original.PlaybackStats.DescribeVersionSwap(plan, versions), PlaybackStats.DescribeVersionSwap(plan, files));
            Assert.DoesNotContain("secret", Show(actual.HudRows()), StringComparison.Ordinal);
            decisions.Add(actual.Decision?.Split(" (")[0].Split(" · ")[0]);

            var duration = Pick(random, Doubles) is { } value && Math.Abs(value) > 1e9 ? 3600.4 : Number(random);
            if (duration is > 1e9) duration = 1e6;
            var (subtitles, playing) = (Text(random, [null, "Off", " Off ", "off", "English", " Spanish (SDH) "]), Playing(random));
            Assert.Equal(Original.PlaybackOptionsInfo.Facts(plan, duration, subtitles, playing), PlaybackOptionsInfo.Facts(plan, duration, subtitles,
                playing is null ? null : new PlayedAudioTrack(playing.Language, playing.Codec, playing.Channels)));
        }
        Assert.Superset(new HashSet<string?> { null, "Direct play", "Transcode", "Remux", "hls", "other version played" }, decisions);
    }

    [Fact]
    public void LabelsMatch()
    {
        foreach (var text in Odd.Concat(VideoCodecs).Concat(AudioCodecs).Concat(Deliveries).Concat(Reasons).Concat(Containers))
        {
            Assert.Equal(Original.PlaybackStats.VideoCodecLabel(text), PlaybackStats.VideoCodecLabel(text));
            Assert.Equal(Original.PlaybackStats.AudioCodecLabel(text), PlaybackStats.AudioCodecLabel(text));
            Assert.Equal(Original.PlaybackStats.DeliveryText(text), PlaybackStats.DeliveryText(text));
            Assert.Equal(Original.PlaybackStats.PlayMethodText(text), PlaybackStats.PlayMethodText(text));
            Assert.Equal(Original.PlaybackStats.ContainerText(text), PlaybackStats.ContainerText(text));
            Assert.Equal(Original.PlaybackStats.DescribeDecisionReason(text), PlaybackStats.DescribeDecisionReason(text));
            Assert.Equal(Original.PlaybackOptionsInfo.VideoCodecName(text), PlaybackOptionsInfo.VideoCodecName(text));
            Assert.Equal(Original.PlaybackOptionsInfo.AudioCodecName(text), PlaybackOptionsInfo.AudioCodecName(text));
        }
        foreach (var phase in Enum.GetValues<PlaybackStatsPhase>().Cast<PlaybackStatsPhase?>().Append(null).Append((PlaybackStatsPhase)99))
            Assert.Equal(Original.PlaybackStats.PhaseLabel(phase), PlaybackStats.PhaseLabel(phase));
    }

    [Fact]
    public void NumbersRoundAsDotnetDoes()
    {
        var random = new Random(2502);
        var numbers = Doubles.OfType<double>().Concat(Enumerable.Range(0, 4000).Select(i => i / 2000.0))
            .Concat(Enumerable.Range(0, 3000).Select(_ => BitConverter.Int64BitsToDouble(random.NextInt64(long.MinValue, long.MaxValue))))
            .Concat(Enumerable.Range(0, 3000).Select(_ => (random.NextDouble() - 0.5) * Math.Pow(10, random.Next(-5, 18))));
        foreach (var number in numbers)
        {
            Assert.Equal(Original.PlaybackStats.RateLabel(number), PlaybackStats.RateLabel(number));
            Assert.Equal(Original.PlaybackStats.FrameRateLabel(number), PlaybackStats.FrameRateLabel(number));
            // BufferingSeconds is the one F1 without a rounding step before it.
            var stats = new PlaybackStats { BufferingCount = 1, BufferingSeconds = number };
            Assert.Equal("1 times, " + number.ToString("F1", CultureInfo.InvariantCulture) + " s", Assert.Single(stats.HudRows()).Value);
        }
        var counts = Counts.OfType<long>().Concat(Enumerable.Range(0, 3000).Select(i => i * 500L + (i % 3 - 1)))
            .Concat(Enumerable.Range(0, 3000).Select(i => 1_000_000 + i * 50_000L + (i % 3 - 1)))
            .Concat(Enumerable.Range(0, 1000).Select(i => random.NextInt64() >> (i % 60)));
        foreach (var count in counts)
        {
            Assert.Equal(Original.PlaybackStats.FormatBitrate(count), PlaybackStats.FormatBitrate(count));
            Assert.Equal(Original.PlaybackStats.ChannelLayoutLabel(count), PlaybackStats.ChannelLayoutLabel(count));
        }
    }

    [Fact]
    public void MetadataIdsPassTheSameCharacters()
    {
        // DeliveryText shows any accepted id, so it tells which characters pass, inside an id and at its ends.
        for (var c = 0; c <= char.MaxValue; c += c is > 0x3100 and < 0xD700 ? 97 : c > 0x250 ? 5 : 1)
        {
            var text = $"x{(char)c}y{(char)c}";
            Assert.Equal(Original.PlaybackStats.DeliveryText(text), PlaybackStats.DeliveryText(text));
        }
    }

    [Fact]
    public void AWithCopyShowsItsOwnValuesAndEqualityIsTheRecords()
    {
        var stats = new PlaybackStats { PlayMethod = "Direct play", Subtitles = "Off" };
        var before = Show(stats.HudRows());
        var copy = stats with { Subtitles = "English" };
        Assert.Equal("Playback|Direct play\nSubtitles|English", Show(copy.HudRows()));
        Assert.Equal(before, Show(stats.HudRows()));
        Assert.Equal(stats, copy with { Subtitles = "Off" });
        Assert.NotEqual(stats, copy);
    }

    [Fact]
    public void AChangedPlanIsReadAgain()
    {
        var plan = new PlaybackPlan { Delivery = "original_http" };
        Assert.Equal("Direct play", PlaybackStats.FromPlan(plan).Decision);
        plan.Delivery = "server_transcode_hls";
        Assert.Equal("Transcode", PlaybackStats.FromPlan(plan).Decision);
    }
}
