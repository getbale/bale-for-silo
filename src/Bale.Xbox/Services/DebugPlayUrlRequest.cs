#if DEBUG_SERVER
using System.Globalization;
using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <param name="SubtitleStream">sub=: the FFmpeg stream index of an embedded image subtitle (PGS, DVD, DVB) to mount
/// through the bitmap sink as a server plan's embedded subtitle would be (PlayerPage.Subtitles.cs); null = none.</param>
internal sealed record DebugPlayUrlRequest(Uri Url, double? StartSeconds, int? SubtitleStream = null)
{
    internal const string Usage = "play-url requires url=<absolute http(s) file URL without user info or fragment>, optional start=<finite non-negative seconds>, optional sub=<FFmpeg stream index 0..65535 of an embedded image subtitle>";
    internal const string FileId = "debug-file";
    /// <summary>The range of the FFmpeg source's bale_subtitle_stream.</summary>
    private const int MaxSubtitleStream = 65535;

    internal static bool TryParse(IReadOnlyDictionary<string, string> query, out DebugPlayUrlRequest request)
    {
        request = null!;
        if (query.Keys.Any(key => key is not ("url" or "start" or "sub"))
            || !query.TryGetValue("url", out var raw) || raw.Length is 0 or > 8192
            || raw.Any(c => char.IsControl(c) || char.IsWhiteSpace(c)) || raw.Contains('\\')
            || !Uri.TryCreate(raw, UriKind.Absolute, out var uri) || uri.Scheme is not ("http" or "https")
            || uri.Host.Length == 0 || uri.UserInfo.Length != 0 || uri.Fragment.Length != 0
            || uri.AbsolutePath.EndsWith(".m3u8", StringComparison.OrdinalIgnoreCase)) return false;
        // Reuse /play's invariant source-seconds validation, including its TimeSpan ceiling.
        var time = new Dictionary<string, string> { ["id"] = FileId };
        if (query.TryGetValue("start", out var start)) time["start"] = start;
        if (!DebugNavigationRequest.TryParse(time, play: true, out var navigation)) return false;
        int? subtitle = null;
        if (query.TryGetValue("sub", out var sub))
        {
            if (sub.Length is 0 or > 5 || !int.TryParse(sub, NumberStyles.None, CultureInfo.InvariantCulture, out var index)
                || index > MaxSubtitleStream) return false;
            subtitle = index;
        }
        request = new(uri, navigation.StartSeconds, subtitle);
        return true;
    }

    // Records otherwise include every property, including a possibly signed URL.
    public override string ToString() => "play-url [redacted-url]";

    internal Bale.Core.Playback.PlaybackPlan Plan(DebugFileProbe? probe = null) => new()
    {
        Delivery = "original_http",
        EffectiveMediaFileId = FileId,
        DecisionReason = "direct_play",
        Stream = new() { Url = Url.AbsoluteUri, Protocol = "http", Container = probe?.Container, MimeType = probe?.MimeType },
        Source = new()
        {
            MediaFileId = FileId, Container = probe?.Container,
            VideoCodec = probe?.Video.Codec, Width = probe?.Video.Width, Height = probe?.Video.Height,
            BitDepth = probe?.Video.BitDepth, VideoProfile = probe?.Video.Profile,
            FrameRate = probe?.FrameRate, DynamicRange = probe?.DynamicRange,
            AudioCodec = probe?.AudioCodec, DurationSeconds = probe?.DurationSeconds,
        },
        Timeline = new() { SourceStartSeconds = 0, PlayerStartSeconds = 0, TimelineOffsetSeconds = 0 },
    };

    /// <summary>The file as a title: the answer a server would give about it, read as every other.</summary>
    internal ItemDetail Detail(DebugFileProbe? probe = null)
    {
        using var answer = new MemoryStream();
        using (var json = new Utf8JsonWriter(answer))
        {
            json.WriteStartObject();
            json.WriteString("content_id", FileId);
            json.WriteString("type", "movie");
            json.WriteString("title", "Debug file");
            json.WriteStartArray("versions");
            if (probe is not null) WriteVersion(json, probe);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return ItemDetail.Read(answer.ToArray(), server: string.Empty);
    }

    private static void WriteVersion(Utf8JsonWriter json, DebugFileProbe probe)
    {
        json.WriteStartObject();
        json.WriteString("file_id", FileId);
        json.WriteString("container", probe.Container);
        json.WriteString("codec_video", probe.Video.Codec);
        json.WriteString("codec_audio", probe.AudioCodec);
        json.WriteBoolean("hdr", probe.DynamicRange is "hdr10" or "hlg");
        json.WriteStartArray("video_tracks");
        json.WriteStartObject();
        json.WriteString("codec", probe.Video.Codec);
        json.WriteNumber("width", probe.Video.Width);
        json.WriteNumber("height", probe.Video.Height);
        json.WriteNumber("bit_depth", probe.Video.BitDepth);
        json.WriteString("pixel_format", probe.Video.PixelFormat);
        json.WriteString("profile", probe.Video.Profile);
        json.WriteString("color_transfer", probe.Video.ColorTransfer);
        json.WriteString("color_primaries", probe.Video.ColorPrimaries);
        json.WriteString("color_space", probe.Video.ColorSpace);
        json.WriteString("color_range", probe.Video.ColorRange);
        json.WriteString("frame_rate", probe.FrameRate?.ToString("R", CultureInfo.InvariantCulture));
        json.WriteEndObject();
        json.WriteEndArray();
        json.WriteEndObject();
    }
}

/// <summary>The one video stream, in FFmpeg's names.</summary>
internal sealed record DebugVideoFacts(string? Codec, int Width, int Height, int BitDepth, string? PixelFormat = null, string? Profile = null,
    string? ColorTransfer = null, string? ColorPrimaries = null, string? ColorSpace = null, string? ColorRange = null);

/// <summary>Only technical stream facts; no URL, file name, tags or media titles leave the probe.</summary>
internal sealed record DebugFileProbe(string Container, DebugVideoFacts Video, string? AudioCodec, double? FrameRate, double? DurationSeconds)
{
    internal string DynamicRange => Video.ColorTransfer switch { "smpte2084" => "hdr10", "arib-std-b67" => "hlg", _ => "sdr" };
    internal string MimeType => Container switch
    {
        "mp4" => "video/mp4", "matroska" => "video/x-matroska", "webm" => "video/webm",
        "avi" => "video/x-msvideo", "mpegts" => "video/mp2t", _ => "application/octet-stream",
    };

    internal string Describe() => string.Create(CultureInfo.InvariantCulture,
        $"probe codec={Video.Codec} size={Video.Width}x{Video.Height} fps={FrameRate:0.###} depth={Video.BitDepth} transfer={Video.ColorTransfer ?? "unknown"} container={Container}");
}
#endif
