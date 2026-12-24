using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using SubtitleFontBundleReference = Bale.Core.Tests.Reference.SubtitleFontBundleReference;

namespace Bale.Core.Tests;

public class PlaybackSubtitlesTests
{
    private static readonly Uri Server = new("https://silo.example.com");

    private const string AssUrl = "/api/v2/stream/session/subtitles/3.ass?file_id=42";
    private const string FontsUrl = "/api/v2/stream/session/subtitles/3/fonts?file_id=42";

    private static PlaybackPlan Plan(string mode = "render", string? url = AssUrl, string? format = "ass",
        string? mime = "text/x-ssa", string? fonts = FontsUrl, double? origin = 0)
    {
        var plan = PlaybackMediaTestSupport.Plan();
        plan.Subtitle = new SubtitleDecision
        {
            Mode = mode,
            TrackId = "file:42:subtitle:3",
            Artifact = url is null ? null : new SubtitleArtifact { Url = url, Format = format, MimeType = mime, TimingOriginSeconds = origin },
            Inventory =
            [
                new SubtitleInventoryItem { TrackId = "file:42:subtitle:2", FontBundleUrl = "/api/v2/stream/session/subtitles/2/fonts?file_id=42" },
                new SubtitleInventoryItem { TrackId = "file:42:subtitle:3", FontBundleUrl = fonts },
            ],
        };
        return plan;
    }

    [Theory]
    [InlineData("render")]
    [InlineData("convert")]
    public void ARenderedAssTrackResolvesItsSidecarAndItsOwnFontBundle(string mode)
    {
        var source = PlaybackSubtitleResolver.Resolve(Plan(mode, origin: 1.5), Server)!;
        Assert.Equal(new Uri("https://silo.example.com" + AssUrl), source.Uri);
        Assert.Equal(new Uri("https://silo.example.com" + FontsUrl), source.FontBundle);
        Assert.Equal(PlaybackSubtitleSource.Ass, source.Format);
        Assert.Equal("ass", source.FormatName);
        Assert.Equal(mode, source.Mode);
        Assert.Equal(1.5, source.TimingOriginSeconds);
        Assert.Equal(source.CacheKey, PlaybackSubtitleResolver.Resolve(Plan(mode), Server)!.CacheKey);
        Assert.NotEqual(source.CacheKey, PlaybackSubtitleResolver.Resolve(Plan(mode, fonts: null), Server)!.CacheKey);
        Assert.NotEqual(source.CacheKey,
            PlaybackSubtitleResolver.Resolve(Plan(mode, url: "/api/v2/stream/session/subtitles/4.ass?file_id=42"), Server)!.CacheKey);
    }

    [Theory]
    [InlineData("off")]
    [InlineData("burn_in")]
    [InlineData("native")]
    [InlineData(null)]
    public void OtherModesNeedNoOverlay(string? mode) => Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(mode!), Server));

    [Fact]
    public void MissingPlansArtifactsAndEmbeddedDecisionsResolveToNothing()
    {
        Assert.Null(PlaybackSubtitleResolver.Resolve(null, Server));
        Assert.Null(PlaybackSubtitleResolver.Resolve(PlaybackMediaTestSupport.Plan(), Server));
        Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(url: null), Server));
        var embedded = Plan();
        embedded.Subtitle!.Embedded = new EmbeddedSubtitle { StreamIndex = 2 };
        Assert.Null(PlaybackSubtitleResolver.Resolve(embedded, Server));
    }

    private static PlaybackPlan EmbeddedPlan(string? mode, long? index)
    {
        var plan = PlaybackMediaTestSupport.Plan();
        plan.Subtitle = new SubtitleDecision
        {
            Mode = mode,
            TrackId = "file:42:subtitle:1",
            Embedded = new EmbeddedSubtitle { StreamIndex = index },
        };
        return plan;
    }

    [Theory]
    [InlineData(0L)]
    [InlineData(3L)]
    [InlineData(65535L)]
    public void RenderedEmbeddedDecisionsResolveToTheirStreamIndex(long index)
    {
        var plan = EmbeddedPlan("render", index);
        Assert.Equal(new PlaybackEmbeddedSubtitle((int)index), PlaybackSubtitleResolver.ResolveEmbedded(plan));
        // No sidecar: the text path stays out of it.
        Assert.Null(PlaybackSubtitleResolver.Resolve(plan, Server));
    }

    [Theory]
    [InlineData("off", 3L)]
    [InlineData("burn_in", 3L)]
    [InlineData("convert", 3L)]
    [InlineData(null, 3L)]
    [InlineData("render", -1L)]
    [InlineData("render", 65536L)]
    [InlineData("render", 4294967299L)]
    [InlineData("render", null)]
    public void OtherEmbeddedDecisionsResolveToNothing(string? mode, long? index) =>
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbedded(EmbeddedPlan(mode, index)));

    private static PlaybackPlan EmbeddedPgsPlan(string? codec = "hdmv_pgs_subtitle", string? url = "/api/v2/stream/session/subtitles/1.sup",
        string mode = "render", long? index = 3, string rowTrack = "file:42:subtitle:1")
    {
        var plan = EmbeddedPlan(mode, index);
        plan.Subtitle!.Inventory =
        [
            new SubtitleInventoryItem { TrackId = "file:42:subtitle:0", Codec = "hdmv_pgs_subtitle", Url = "/api/v2/stream/session/subtitles/0.sup" },
            new SubtitleInventoryItem { TrackId = rowTrack, Codec = codec, Url = url },
        ];
        return plan;
    }

    [Fact]
    public void ADirectPlansEmbeddedPgsTrackDrawsFromItsSupWindows()
    {
        var source = PlaybackSubtitleResolver.ResolveEmbeddedPgs(EmbeddedPgsPlan(), Server);
        Assert.NotNull(source);
        Assert.True(source.IsBitmap);
        Assert.Equal(new Uri(Server, "/api/v2/stream/session/subtitles/1.sup"), source.Uri);
        Assert.Equal("render", source.Mode);
        Assert.Equal(0, source.TimingOriginSeconds);
        Assert.Null(source.FontBundle);
        // The demuxer path still resolves, but the player asks for the windows first (PlayerPage.Subtitles.cs).
        Assert.NotNull(PlaybackSubtitleResolver.ResolveEmbedded(EmbeddedPgsPlan()));
    }

    [Theory]
    [InlineData("dvd_subtitle", "/api/v2/stream/session/subtitles/1.sup", "render", 3L, "file:42:subtitle:1")]
    [InlineData("dvb_subtitle", "/api/v2/stream/session/subtitles/1.sup", "render", 3L, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", null, "render", 3L, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", "", "render", 3L, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", "/api/v2/stream/session/subtitles/1.vtt", "render", 3L, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", "https://elsewhere.example.com/api/v2/stream/session/subtitles/1.sup", "render", 3L, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", "/api/v2/stream/session/subtitles/1.sup", "off", 3L, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", "/api/v2/stream/session/subtitles/1.sup", "render", null, "file:42:subtitle:1")]
    [InlineData("hdmv_pgs_subtitle", "/api/v2/stream/session/subtitles/1.sup", "render", 3L, "file:42:subtitle:9")]
    public void OnlyARenderedEmbeddedPgsTrackWithItsOwnServerSupResolves(string? codec, string? url, string mode, long? index, string rowTrack) =>
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbeddedPgs(EmbeddedPgsPlan(codec, url, mode, index, rowTrack), Server));

    [Fact]
    public void PackagedAndTextPlansHaveNoEmbeddedPgsWindows()
    {
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbeddedPgs(null, Server));
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbeddedPgs(PlaybackMediaTestSupport.Plan(), Server));
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbeddedPgs(Plan(), Server));
    }

    [Fact]
    public void ThePlayerDrawsEmbeddedPgsFromWindowsBeforeTheDemuxer()
    {
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Subtitles.cs.txt")).ReplaceLineEndings("\n");
        var windows = source.IndexOf("attempt.Client.Playback.ResolveEmbeddedPgs(attempt.Plan!) is { } pgs", StringComparison.Ordinal);
        Assert.True(windows > 0);
        Assert.True(windows < source.IndexOf("attempt.Client.Playback.ResolveEmbeddedSubtitles(attempt.Plan!)", StringComparison.Ordinal));
        Assert.Contains("StartPgsSubtitles(attempt, media, pgs);", source);
    }

    [Fact]
    public void PlansWithoutAnEmbeddedStreamResolveToNoEmbeddedTrack()
    {
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbedded(null));
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbedded(PlaybackMediaTestSupport.Plan()));
        // A text sidecar decision carries no embedded stream.
        Assert.Null(PlaybackSubtitleResolver.ResolveEmbedded(Plan()));
    }

    [Theory]
    [InlineData("ass", null, 0u)]
    [InlineData("SSA", null, 0u)]
    [InlineData(null, "text/x-ssa", 0u)]
    [InlineData("srt", "application/x-subrip", 1u)]
    [InlineData("subrip", null, 1u)]
    [InlineData(null, "application/x-subrip", 1u)]
    [InlineData("vtt", "text/vtt", 2u)]
    [InlineData("webvtt", null, 2u)]
    [InlineData(null, "text/vtt; charset=utf-8", 2u)]
    [InlineData("mystery", "text/vtt", 2u)]
    [InlineData("sup", "application/octet-stream", 3u)]
    [InlineData("pgs", null, 3u)]
    [InlineData(null, "application/pgs", 3u)]
    public void FormatAndMimeTypePickTheOverlayFormat(string? format, string? mime, uint expected) =>
        Assert.Equal(expected, PlaybackSubtitleResolver.Resolve(Plan(format: format, mime: mime), Server)!.Format);

    [Theory]
    [InlineData("dvd_subtitle", "application/octet-stream")]
    [InlineData("sub", null)]
    [InlineData("idx", null)]
    [InlineData("dvb_subtitle", null)]
    [InlineData(null, null)]
    public void UnknownFormatsAreNotLoaded(string? format, string? mime) =>
        Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(format: format, mime: mime), Server));

    [Theory]
    [InlineData("/api/v2/stream/session/subtitles/3.srt?file_id=42&original=1")]
    [InlineData("/api/v2/stream/session/subtitles/3.vtt?file_id=42&downloaded_subtitle_id=7")]
    [InlineData("/api/v2/stream/session/subtitles/0.vtt?file_id=407&embedded_stream_index=3")]
    [InlineData("/api/v2/stream/session/subtitles/0.srt?file_id=42&original=1&external_subtitle_key=0123456789abcdefaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    [InlineData("/api/v2/stream/session/subtitles/2/fonts?file_id=42&embedded_stream_index=5")]
    [InlineData("/api/v2/stream/session/subtitles/3")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?file_id=42&embedded_stream_index=3&windowed=1&position=120.5&duration=180")]
    public void ServerSubtitleUrlShapesAreAccepted(string url) =>
        Assert.Equal(new Uri("https://silo.example.com" + url), PlaybackMediaUrl.ResolveSubtitle(url, Server));

    [Theory]
    [InlineData("https://silo.example.com/api/v2/stream/session/subtitles/3.ass")]
    [InlineData("//elsewhere.example.com/api/v2/stream/session/subtitles/3.ass")]
    [InlineData("/api/v2/stream/session/file.mp4")]
    [InlineData("/api/v2/stream/session/subtitles/3/fonts/extra")]
    [InlineData("/api/v2/stream/session/subtitles/../../admin")]
    [InlineData("/api/v2/items/subtitles/3.ass")]
    [InlineData("/api/v2/stream/session/subtitles/3.ass?file_id=42&file_id=43")]
    [InlineData("/api/v2/stream/session/subtitles/3.ass?file_id=abc")]
    [InlineData("/api/v2/stream/session/subtitles/0.srt?file_id=42&external_subtitle_key=../x")]
    [InlineData("/api/v2/stream/session/subtitles/3.ass?original=0")]
    [InlineData("/api/v2/stream/session/subtitles/3.ass?redirect=1")]
    [InlineData("/api/v2/stream/session/subtitles/3.ass#x")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?windowed=2")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?position=-1")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?position=NaN")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?position=Infinity")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?duration=0")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?duration=3601")]
    [InlineData("/api/v2/stream/session/subtitles/0.sup?windowed=1&windowed=1")]
    public void OtherSubtitleUrlsAreRefused(string url)
    {
        Assert.Null(PlaybackMediaUrl.ResolveSubtitle(url, Server));
        Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(url: url), Server));
    }

    [Fact]
    public void TheMediaResolverStillRefusesSubtitleQueries() =>
        Assert.Null(PlaybackMediaUrl.Resolve(AssUrl, Server));

    [Fact]
    public void FontsNeedAnAssTrackItsOwnInventoryRowAndAValidUrl()
    {
        Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(url: "/api/v2/stream/session/subtitles/3.vtt", format: "vtt", mime: "text/vtt"), Server)!.FontBundle);
        Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(fonts: "https://elsewhere.example.com/fonts"), Server)!.FontBundle);
        Assert.Null(PlaybackSubtitleResolver.Resolve(Plan(fonts: "/api/v2/stream/session/subtitles/3.ass"), Server)!.FontBundle);
        var other = Plan();
        other.Subtitle!.TrackId = "file:42:subtitle:9";
        Assert.Null(PlaybackSubtitleResolver.Resolve(other, Server)!.FontBundle);
    }

    [Fact]
    public void BothFontBundleShapesParse()
    {
        var first = Convert.ToBase64String([1, 2, 3]);
        var second = Convert.ToBase64String([4, 5]);
        var v2 = SubtitleStagingCalls.ParseFonts(Encoding.UTF8.GetBytes(
            $$"""{"count":2,"items":[{"name":"A.ttf","mime":"font/ttf","data":"{{first}}"},{"data":"{{second}}","name":"B.otf"}]}"""));
        var v1 = SubtitleStagingCalls.ParseFonts(Encoding.UTF8.GetBytes(
            $$"""[{"name":"A.ttf","data":"{{first}}"},{"name":"B.otf","data":"{{second}}"}]"""));
        foreach (var fonts in new[] { v2, v1 })
        {
            Assert.Equal(new[] { "A.ttf", "B.otf" }, fonts.Select(font => font.Name));
            Assert.Equal(new byte[] { 1, 2, 3 }, fonts[0].Data);
            Assert.Equal(new byte[] { 4, 5 }, fonts[1].Data);
        }
    }

    [Fact]
    public void UnusableFontEntriesAreSkipped()
    {
        var good = Convert.ToBase64String([9]);
        var fonts = SubtitleStagingCalls.ParseFonts(Encoding.UTF8.GetBytes(
            $$"""{"items":[{"name":"bad","data":"!!not base64!!"},{"name":"none"},{"name":"empty","data":""},7,{"name":"number","data":5},{"data":"{{good}}"}]}"""));
        var font = Assert.Single(fonts);
        Assert.Equal(string.Empty, font.Name);
        Assert.Equal(new byte[] { 9 }, font.Data);
        Assert.Empty(SubtitleStagingCalls.ParseFonts("{}"u8));
        Assert.Empty(SubtitleStagingCalls.ParseFonts("""{"items":null}"""u8));
        Assert.Empty(SubtitleStagingCalls.ParseFonts("[]"u8));
        Assert.Empty(SubtitleStagingCalls.ParseFonts("\"text\""u8));
    }

    [Fact]
    public void FontCapsAreEnforced()
    {
        var one = Convert.ToBase64String([1]);
        var many = "[" + string.Join(",", Enumerable.Repeat($$"""{"name":"f","data":"{{one}}"}""", SubtitleFontBundleReference.MaxFonts + 5)) + "]";
        Assert.Equal(SubtitleFontBundleReference.MaxFonts, SubtitleStagingCalls.ParseFonts(Encoding.UTF8.GetBytes(many)).Count);

        var big = Convert.ToBase64String(new byte[12 * 1024 * 1024]);
        var heavy = "[" + string.Join(",", Enumerable.Repeat($$"""{"name":"f","data":"{{big}}"}""", 3)) + "]";
        Assert.Equal(2, SubtitleStagingCalls.ParseFonts(Encoding.UTF8.GetBytes(heavy)).Count);
    }

    [Fact]
    public void MalformedFontJsonFailsWithoutQuotingThePayload()
    {
        var error = Assert.Throws<InvalidDataException>(() => SubtitleStagingCalls.ParseFonts("""{"items":[{"name":"secret-name","data":"""u8));
        Assert.DoesNotContain("secret-name", error.Message);
    }

    [Fact]
    public void ByteOrderMarksAreRemovedForTheOverlay()
    {
        var text = "1\n00:00:01,000 --> 00:00:02,000\nHé\n";
        var utf8 = Encoding.UTF8.GetBytes(text);
        Assert.Same(utf8, SubtitleStagingCalls.ToUtf8(utf8));
        Assert.Equal(utf8, SubtitleStagingCalls.ToUtf8([0xEF, 0xBB, 0xBF, .. utf8]));
        Assert.Equal(utf8, SubtitleStagingCalls.ToUtf8([0xFF, 0xFE, .. Encoding.Unicode.GetBytes(text)]));
        Assert.Equal(utf8, SubtitleStagingCalls.ToUtf8([0xFE, 0xFF, .. Encoding.BigEndianUnicode.GetBytes(text)]));
    }

    [Fact]
    public void APgsTrackIsABitmapSourceWhoseWindowsReplaceTheOneInItsAddress()
    {
        var source = PlaybackSubtitleResolver.Resolve(Plan(format: "sup", mime: "application/octet-stream",
            url: "/api/v2/stream/session/subtitles/3.sup?file_id=42&windowed=1&position=0&duration=180"), Server)!;
        Assert.True(source.IsBitmap);
        Assert.Equal("sup", source.FormatName);
        Assert.Null(source.FontBundle);
        var window = PgsSubtitleRange.At(1500).RequestUri(source.Uri);
        Assert.Equal("?file_id=42&windowed=1&position=1470&duration=180", window.Query);
        Assert.Equal(window, PlaybackMediaUrl.ResolveSubtitle(window.PathAndQuery, Server));
    }

    [Fact]
    public void AutoKeepsRenderableEmbeddedPgsAndSelectsForcedPgsInTheAudioLanguage()
    {
        var files = TitleTestSupport.Files(new FileVersion
        {
            AudioTracks = [new() { Language = "en" }],
            SubtitleTracks =
            [
                new() { Codec = "srt", Language = "en", External = true },
                new() { Codec = "hdmv_pgs_subtitle", Language = "eng", External = false },
                new() { Codec = "hdmv_pgs_subtitle", Language = "eng", Forced = true },
            ],
        });
        Assert.Equal(1, Auto("always", showForced: false));
        Assert.Equal(2, Auto("auto", showForced: true));
        // Off.
        Assert.Equal(-1, Auto("auto", showForced: false));
        Assert.Equal(2, Auto("off", showForced: true));

        int? Auto(string mode, bool showForced) => files.Launch(new("en", new("en", mode, showForced), new([]))).SubtitleIndex;
    }
}
