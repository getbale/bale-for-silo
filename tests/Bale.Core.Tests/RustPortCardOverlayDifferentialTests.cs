using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortCardOverlayDifferentialTests
{
    private static readonly string[] ItemIds =
    [
        "resolution", "hdr", "resolution_hdr", "resolution_hdr_audio", "audio", "audio_channels",
        "video_codec", "container", "aspect_ratio", "release_type", "edition", "multi_audio",
        "multi_sub", "rating_imdb", "rating_tmdb", "rating_rt", "rating_rt_audience", "content_rating",
        "advisory_age", "year", "runtime", "original_language", "studio", "network", "show_status",
        "request_status", "availability", "unknown_item",
    ];

    private static readonly string[] Positions =
        ["top-left", "bottom-left", "bottom-right", "left-edge", "right-edge", "top-right", "invalid"];

    private static readonly string[] Presets =
        ["minimal", "classic", "vibrant", "pill", "square", "plate", "band", "unknown"];

    private static readonly string[] Shapes = ["pill", "rounded", "square", "other"];
    private static readonly string[] Weights = ["regular", "semibold", "extrabold", "bold"];

    private static readonly string ValidImg1 = new string('a', 64) + ".webp";
    private static readonly string ValidImg2 = new string('0', 32) + new string('f', 32) + ".webp";
    private static readonly string InvalidImg = new string('A', 64) + ".webp";

    [Fact]
    public void MetricsAndColorMatchReferenceOnRandomInputs()
    {
        var rng = new Random(14001);
        var presets = Enum.GetValues<CardOverlayPreset>();

        for (int i = 0; i < 1000; i++)
        {
            var preset = presets[rng.Next(presets.Length)];
            CardOverlayStyle? style = rng.Next(4) == 0 ? null : new CardOverlayStyle(
                Size: rng.Next(2) == 0 ? null : 0.75 + rng.NextDouble() * 1.25,
                Shape: rng.Next(3) == 0 ? null : Shapes[rng.Next(Shapes.Length)],
                Background: rng.Next(2) == 0 ? null : RandomHex(rng, 8),
                TextColor: rng.Next(2) == 0 ? null : RandomHex(rng, 6),
                BorderColor: rng.Next(2) == 0 ? null : RandomHex(rng, 8),
                BorderWidth: rng.Next(2) == 0 ? null : rng.Next(0, 4),
                Weight: rng.Next(2) == 0 ? null : (rng.Next(3) switch { 0 => 400, 1 => 600, _ => 800 }),
                Uppercase: rng.Next(3) switch { 0 => null, 1 => true, _ => false },
                Shadow: rng.Next(3) switch { 0 => null, 1 => true, _ => false });

            double cardWidth = 40 + rng.NextDouble() * 300;
            bool wide = rng.Next(2) == 0;
            double refPoster = 60 + rng.NextDouble() * 140;
            double rasterScale = rng.Next(4) switch { 0 => 1.0, 1 => 1.5, 2 => 2.0, _ => 3.0 };

            var expected = CardOverlayMetricsReference.Measure(preset, style, cardWidth, wide, refPoster, rasterScale);
            var actual = CardOverlayMetrics.Measure(preset, style, cardWidth, wide, refPoster, rasterScale);
            Assert.Equal(expected, actual);
        }

        string?[] hexSamples =
        [
            null, "", "#", "#123456", "#12345678", "#abcdef", "#ABCDEF00", "#12345", "#1234567",
            "#123456789", "x112233", "#  1234", "#zzzzzz", "#00000000", "#ffffffff",
        ];
        foreach (var sample in hexSamples)
            Assert.Equal(CardOverlayMetricsReference.ParseColor(sample), CardOverlayColor.Parse(sample));

        for (int i = 0; i < 1000; i++)
        {
            var c1 = new CardOverlayColor((byte)rng.Next(256), (byte)rng.Next(256), (byte)rng.Next(256), (byte)rng.Next(256));
            var c2 = new CardOverlayColor((byte)rng.Next(256), (byte)rng.Next(256), (byte)rng.Next(256), (byte)rng.Next(256));
            double share = rng.NextDouble();

            Assert.Equal(CardOverlayMetricsReference.Tint(c1, c2, share), CardOverlayCalls.Tint(c1, c2, share));
            Assert.Equal(CardOverlayMetricsReference.Contrast(c1, c2), CardOverlayCalls.Contrast(c1, c2), 12);
            Assert.Equal(CardOverlayMetricsReference.ReadableText(c1), CardOverlayCalls.ReadableText(c1));
        }
    }

    [Fact]
    public void PreferencesAndResolveMatchReferenceOnRandomInputs()
    {
        var rng = new Random(14002);

        for (int i = 0; i < 300; i++)
        {
            var effectiveJson = BuildRandomEffective(rng);
            var configJson = BuildRandomConfig(rng);

            using var effDoc = effectiveJson is null ? null : JsonDocument.Parse(effectiveJson);
            using var cfgDoc = configJson is null ? null : JsonDocument.Parse(configJson);
            var eff = effDoc?.RootElement ?? default;
            var cfg = cfgDoc?.RootElement ?? default;

            var expected = CardOverlayPreferencesReference.FromResponses(eff, cfg);
            var actual = CardOverlayCalls.Read(eff, cfg);

            Assert.Equal(expected.Enabled, actual.Enabled);
            Assert.Equal(expected.Source, actual.Source);
            Assert.Equal(expected.SourceDocument, actual.SourceDocument);
            Assert.Equal(expected.Preset, actual.Preset);
            Assert.Equal(expected.Style, actual.Style);
            Assert.Equal(expected.Images, actual.Images);

            var values = BuildRandomValues(rng);
            Assert.Equal(expected.Resolve(values), actual.Resolve(values));
        }
    }

    [Fact]
    public void CatalogValuesMatchReferenceOnRandomInputs()
    {
        var rng = new Random(14003);
        string?[] resolutions = [null, "", "2160p", "1080p", "720p", "480p", "4K", "  1080P "];
        string?[] hdrs = [null, "", "HDR10", "DV", "DV HDR10", "HDR10+", "HLG"];
        string?[] audios = [null, "", "ATMOS", "DTS-HD MA", "AAC"];
        string?[] statuses = [null, "", "Returning", "returning series", "continuing", "in_production", "Ended", "canceled", "Cancelled", "upcoming", "planned", "Other"];
        string?[] langs = [null, "", "en", "fr", "ja", "xx-invalid", "pt-BR", "zh-Hant-TW", "es-419", "fil", "english", "und"];

        for (int i = 0; i < 400; i++)
        {
            var item = new CatalogItem
            {
                ContentId = $"movie:{i}",
                Type = "movie",
                Title = $"Title {i}",
                OverlaySummary = rng.Next(8) == 0 ? null : new CatalogItemOverlay
                {
                    Resolution = resolutions[rng.Next(resolutions.Length)],
                    Hdr = hdrs[rng.Next(hdrs.Length)],
                    Audio = audios[rng.Next(audios.Length)],
                    AudioChannels = rng.Next(2) == 0 ? null : "5.1",
                    VideoCodec = rng.Next(2) == 0 ? null : "HEVC",
                    Container = rng.Next(2) == 0 ? null : "MKV",
                    AspectRatio = rng.Next(2) == 0 ? null : "2.39:1",
                    ReleaseType = rng.Next(2) == 0 ? null : "BLURAY",
                    Edition = rng.Next(2) == 0 ? null : "Director's Cut",
                    MultiAudio = rng.Next(3) switch { 0 => null, 1 => true, _ => false },
                    MultiSub = rng.Next(3) switch { 0 => null, 1 => true, _ => false },
                },
                RatingImdb = rng.Next(3) == 0 ? null : Math.Round(rng.NextDouble() * 12.0 - 1.0, 2),
                RatingTmdb = rng.Next(3) == 0 ? null : Math.Round(rng.NextDouble() * 12.0 - 1.0, 2),
                RatingRtCritic = rng.Next(3) == 0 ? null : rng.Next(-5, 110),
                RatingRtAudience = rng.Next(3) == 0 ? null : rng.Next(-5, 110),
                ContentRating = rng.Next(2) == 0 ? null : "PG-13",
                AdvisoryAge = rng.Next(3) == 0 ? null : rng.Next(-2, 21),
                Year = rng.Next(3) == 0 ? null : rng.Next(-1, 2030),
                Runtime = rng.Next(3) == 0 ? null : rng.Next(-5, 240),
                OriginalLanguage = langs[rng.Next(langs.Length)],
                Studios = rng.Next(3) == 0 ? null : ["  ", "Studio A", "Studio B"],
                Networks = rng.Next(3) == 0 ? null : ["Network X"],
                ShowStatus = statuses[rng.Next(statuses.Length)],
                Availability = rng.Next(3) == 0 ? null : new CatalogAvailability
                {
                    Have = rng.Next(0, 15),
                    Total = rng.Next(-1, 15),
                },
            };

            var expected = CardOverlayValuesReference.FromCatalog(item);
            var actual = CardOverlayCalls.ValuesFromCatalog(item);
            Assert.Equal(expected.Count, actual.Count);
            foreach (var (key, value) in expected)
                Assert.Equal(value, actual[key]);
        }
    }

    private static string RandomHex(Random rng, int digits)
    {
        if (rng.Next(6) == 0) return "not-a-color";
        const string chars = "0123456789abcdefABCDEF";
        var buf = new char[digits + 1];
        buf[0] = '#';
        for (int i = 1; i < buf.Length; i++) buf[i] = chars[rng.Next(chars.Length)];
        return new string(buf);
    }

    private static string? BuildRandomEffective(Random rng)
    {
        if (rng.Next(4) == 0) return null;
        var items = new List<string>();
        if (rng.Next(3) != 0)
        {
            var doc = rng.Next(4) switch
            {
                0 => "null",
                1 => JsonSerializer.Serialize(BuildRandomDocument(rng)),
                2 => "\"not-json\"",
                _ => BuildRandomDocument(rng),
            };
            items.Add($$"""{"key":"ui.card_overlays","value":{{doc}}}""");
        }
        if (rng.Next(3) != 0)
        {
            var en = rng.Next(2) == 0 ? "true" : "false";
            items.Add($$"""{"key":"ui.card_overlays_enabled","value":{{en}}}""");
        }
        return $$"""{"items":[{{string.Join(',', items)}}]}""";
    }

    private static string? BuildRandomConfig(Random rng)
    {
        if (rng.Next(4) == 0) return null;
        var en = rng.Next(3) switch { 0 => "true", 1 => "false", _ => "null" };
        var defaults = rng.Next(3) == 0 ? "null" : BuildRandomDocument(rng);
        var images = $$"""[{"ref":"{{ValidImg1}}","width":64,"height":32},{"ref":"{{ValidImg2}}","width":48,"height":48},{"ref":"{{InvalidImg}}","width":10,"height":10}]""";
        return $$"""{"enabled":{{en}},"defaults":{{defaults}},"images":{{images}}}""";
    }

    private static string BuildRandomDocument(Random rng)
    {
        bool v2 = rng.Next(3) != 0;
        var itemEntries = new List<string>();
        for (int j = 0; j < 6; j++)
        {
            var id = ItemIds[rng.Next(ItemIds.Length)];
            var enabled = rng.Next(2) == 0 ? "true" : "false";
            var pos = Positions[rng.Next(Positions.Length)];
            var accent = RandomHex(rng, 6);
            var img = rng.Next(3) switch { 0 => ValidImg1, 1 => InvalidImg, _ => "" };
            var showIcon = rng.Next(3) switch { 0 => "true", 1 => "false", _ => "null" };
            itemEntries.Add($$$"""
                "{{{id}}}":{"enabled":{{{enabled}}},"position":"{{{pos}}}","accentColor":"{{{accent}}}","showIcon":{{{showIcon}}},"image":"{{{img}}}","valueImages":{"2160p":"{{{ValidImg2}}}","bad":"{{{InvalidImg}}}"}}
                """);
        }

        var itemsObj = "{" + string.Join(',', itemEntries) + "}";
        if (!v2) return itemsObj;

        var preset = Presets[rng.Next(Presets.Length)];
        var order = new[] { ItemIds[rng.Next(ItemIds.Length)], ItemIds[rng.Next(ItemIds.Length)], "resolution" };
        var orderJson = JsonSerializer.Serialize(order);
        var shape = Shapes[rng.Next(Shapes.Length)];
        var weight = Weights[rng.Next(Weights.Length)];
        var size = (0.5 + rng.NextDouble() * 2.0).ToString("0.00", System.Globalization.CultureInfo.InvariantCulture);
        var bw = rng.Next(-1, 5);
        var bg = RandomHex(rng, 8);
        var tc = RandomHex(rng, 6);
        var bc = RandomHex(rng, 8);
        return $$$"""
            {"version":2,"preset":"{{{preset}}}","order":{{{orderJson}}},"items":{{{itemsObj}}},"style":{"size":{{{size}}},"shape":"{{{shape}}}","background":"{{{bg}}}","textColor":"{{{tc}}}","borderColor":"{{{bc}}}","borderWidth":{{{bw}}},"fontWeight":"{{{weight}}}","uppercase":{{{(rng.Next(2) == 0 ? "true" : "false")}}},"shadow":{{{(rng.Next(2) == 0 ? "true" : "false")}}}}}
            """;
    }

    private static Dictionary<string, CardOverlayValue> BuildRandomValues(Random rng)
    {
        var values = new Dictionary<string, CardOverlayValue>(StringComparer.Ordinal);
        foreach (var id in ItemIds)
        {
            if (rng.Next(2) == 0) continue;
            values[id] = new CardOverlayValue(
                Label: $"L-{id}",
                Key: rng.Next(2) == 0 ? "2160p" : id,
                SourceMark: rng.Next(3) == 0 ? "IMDb" : null,
                Score: rng.Next(3) == 0 ? "8.5" : null,
                Accent: rng.Next(3) == 0 ? "#112233" : null);
        }
        return values;
    }
}
