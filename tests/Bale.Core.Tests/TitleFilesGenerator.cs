using System.Text.Json;
using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

/// <summary>
/// Random titles in the server's form for the rules about a title's files: the values those rules turn on, and now and then
/// one of another JSON type. Never what makes the generated client throw (a fraction for a whole number): there Rust goes on
/// by design.
/// </summary>
internal sealed class TitleFilesGenerator(Random random)
{
    private static readonly string?[] Resolutions =
        [null, "", "4K", "4k hdr", "2160p", " UHD ", "8K", "1080p", "1080p", "1080i", "FHD", "720p", "HD", "576i", "SD", "1440p", "weird ß ı ſ"];

    private static readonly string?[] VideoCodecs = [null, "", "hevc", "hevc", "H265", "av1", "AV1", "avc1", "h264", "mpeg2video", "vp9", "dvh1.08", "vc1"];
    private static readonly string?[] Ranges = [null, "", "SDR", "HDR10", "hlg", "HDR10+", "DOVI", "Dolby Vision", " dv "];

    // Without PCM, which C# wrote as the file has it ("PCM_S16LE").
    private static readonly string?[] AudioCodecs = [null, "", "eac3", "E-AC-3", "ac3", "aac_lc", "mp3", "truehd", "dts-hd ma", "FLAC", "opus", "eac3 joc"];
    private static readonly string?[] Layouts = [null, "", "5.1(side)", "7.1", "Stereo", "mono", "Atmos", "7.1 ATMOS"];

    internal static readonly string?[] Languages =
    [
        null, "", "und", "UND", "en", "eng", "ENG", " en-US ", "en_GB", "fr", "fre", "fra-CA", "es", "spa", "es-419", "zh-Hans", "zh_Hant", "chi", "cze", "pt-BR",
        "por", "pt-PT", "nob", "ja", "jpn", "qaa", "xx-yy", "English", "french", "mul", "fil",
    ];

    private static readonly string?[] AudioTitles =
        [null, null, "", " ", "Commentary", "Director's commentary", "Audio description", "English", "Dolby AC-3 5.1", "DTS", "Isolated Score", "日本語"];

    private static readonly string?[] SubtitleTitles =
        [null, null, "", " ", "English", "SDH", "cc", "Forced", "Signs & Songs", "English [CC]", "Latin American", "Spanish (LATIN American)", "x.idx", "日本語字幕"];

    private static readonly string?[] SubtitleCodecs =
        [null, "", "srt", "SRT", "subrip", "ass", "webvtt", "mov_text", "hdmv_pgs_subtitle", "pgs", "dvd_subtitle", "dvb_teletext"];

    private static readonly string?[] EditionKeys = [null, null, "", "extended", "extended", "theatrical", "directors_cut", " imax "];
    private static readonly string?[] Modes = [null, "", "auto", "AUTO", "off", "always", "foreign"];
    private static readonly double[] Seconds = [0, -3, 12.5, 80, 1200, 1290.25, 5400.5];

    public T Pick<T>(IReadOnlyList<T> values) => values[random.Next(values.Count)];

    public bool Chance(int percent) => random.Next(100) < percent;

    /// <summary>A title's answer. Its files are "f0" and on, sometimes one without a name or two of the same.</summary>
    /// <param name="files">How many; without it none to six.</param>
    public JsonObject Title(string id = "film", string type = "movie", string? series = null, int? files = null)
    {
        var versions = new JsonArray();
        for (var i = 0; i < (files ?? random.Next(7)); i++) versions.Add(Entry(File(i)));
        var title = new JsonObject { ["content_id"] = id, ["type"] = type, ["title"] = "Title " + id };
        if (series is not null) title["series_id"] = series;
        Put(title, "versions", versions);
        Put(title, "playback_variants", Variants(versions));
        Put(title, "effective_subtitle_language", Chance(50) ? Pick(Languages) : null);
        Put(title, "effective_subtitle_mode", Chance(50) ? Pick(Modes) : null);
        PutFlag(title, "effective_show_forced_subtitles");
        Put(title, "effective_subtitle_track_signature", Chance(50) ? null : Signature(versions));
        var watched = new JsonObject();
        Put(watched, "position_seconds", Chance(50) ? 600.5 : null);
        Put(watched, "last_file_id", Chance(50) ? $"f{random.Next(7)}" : null);
        Put(watched, "last_edition_key", Chance(40) ? Pick(EditionKeys) : null);
        Put(title, "user_data", watched);
        return title;
    }

    private JsonObject File(int place)
    {
        var file = new JsonObject { ["unknown_field"] = 1.5 };
        var isHdrFilm = Chance(25);
        Put(file, "file_id", random.Next(15) switch { 0 => null, 1 => "f0", _ => $"f{place}" });
        Put(file, "resolution", Pick(Resolutions));
        Put(file, "codec_video", isHdrFilm ? "hevc" : Pick(VideoCodecs));
        Put(file, "codec_audio", Pick(AudioCodecs));
        Put(file, "container", Pick(new[] { null, "", "mkv", " mp4 " }));
        Put(file, "bitrate", Pick(new long?[] { null, 0, 8_000, 30_000, 60_000 }));
        Put(file, "file_size", Pick(new long?[] { null, -1, 0, 49_999, 1_250_000, 999_950_000, 1_005_000_000, 99_995_000_000, long.MaxValue }));
        PutFlag(file, "hdr");
        Put(file, "effective_audio_track_index", Pick(new long?[] { null, null, -1, 0, 1, 2, 9, long.MaxValue }));
        Put(file, "edition_key", Pick(EditionKeys));
        Put(file, "edition_raw", Pick(new[] { null, "", "Extended Cut", "IMAX" }));
        Put(file, "presentation_kind", Pick(new[] { null, "single", "multipart_movie", "multipart_movie", "split_episode" }));
        Put(file, "presentation_group_key", Pick(new[] { null, null, "", "a", "b" }));
        Put(file, "presentation_part_index", Pick(new long?[] { null, null, 0, 1, 2 }));
        Put(file, "presentation_part_total", Pick(new long?[] { null, null, 1, 2 }));
        Put(file, "video_tracks", isHdrFilm ? new JsonArray(HdrVideo()) : Tracks(2, Video));
        Put(file, "audio_tracks", Tracks(4, Audio));
        Put(file, "subtitle_tracks", Tracks(6, Subtitle));
        Put(file, "chapters", Tracks(3, Chapter));
        foreach (var name in new[] { "intro", "credits", "recap", "preview" }) Put(file, name, Chance(50) ? null : Marker());
        return file;
    }

    private JsonObject Video()
    {
        var track = new JsonObject();
        Put(track, "codec", Pick(VideoCodecs));
        Put(track, "height", Pick(new long?[] { null, 0, 480, 720, 1080, 2160 }));
        Put(track, "width", Pick(new long?[] { null, 1280, 1920, 3840 }));
        Put(track, "bitrate", Pick(new long?[] { null, 0, 8_000, 50_000 }));
        Put(track, "frame_rate", Pick(new[] { null, "", "24", "24000/1001", "60", "x" }));
        Put(track, "profile", Pick(new[] { null, "Main", "main 10", "High" }));
        Put(track, "dolby_vision", Chance(15) ? "x" : null);
        Put(track, "video_range", Pick(Ranges));
        Put(track, "video_range_type", Pick(Ranges));
        Put(track, "bit_depth", Pick(new long?[] { null, 8, 10, 12 }));
        Put(track, "pixel_format", Pick(new[] { null, "yuv420p10le", "yuv422p10le", "p010le" }));
        Put(track, "color_transfer", Pick(new[] { null, "smpte2084", "arib-std-b67", "bt709" }));
        Put(track, "color_primaries", Pick(new[] { null, "bt2020", "bt709" }));
        Put(track, "color_space", Pick(new[] { null, "bt2020nc", "bt709" }));
        Put(track, "dv_profile", Pick(new long?[] { null, null, 5, 7, 8 }));
        Put(track, "dv_bl_compat_id", Pick(new long?[] { null, null, 0, 1, 4 }));
        foreach (var name in new[] { "hdr10_plus", "dv_bl_present", "dv_config_present", "dv_el_present", "dv_bl_compat_id_present" }) PutFlag(track, name);
        return track;
    }

    /// <summary>What the console maps for an SDR display, when nothing about it is odd.</summary>
    private JsonObject HdrVideo()
    {
        var track = new JsonObject();
        foreach (var (name, value) in new (string, JsonNode)[]
        {
            ("codec", "hevc"), ("profile", "Main 10"), ("bit_depth", 10), ("pixel_format", "yuv420p10le"), ("width", 1920), ("height", 1080), ("frame_rate", "24"),
            ("color_transfer", Pick(new[] { "smpte2084", "arib-std-b67" })), ("color_primaries", "bt2020"), ("color_space", "bt2020nc"),
        }) Put(track, name, value);
        return track;
    }

    private JsonObject Audio()
    {
        var track = new JsonObject();
        // Often alike, so that the title, the codec and the order decide between them.
        Put(track, "language", Chance(50) ? Pick(new[] { "en", "eng", "ja" }) : Pick(Languages));
        Put(track, "title", Pick(AudioTitles));
        Put(track, "embedded_title", Pick(AudioTitles));
        Put(track, "codec", Pick(AudioCodecs));
        Put(track, "layout", Pick(Layouts));
        Put(track, "channels", Pick(new long?[] { null, 0, 1, 2, 2, 6, 6, 8, 12 }));
        Put(track, "bitrate", Pick(new long?[] { null, 0, 128, 640 }));
        PutFlag(track, "default");
        return track;
    }

    private JsonObject Subtitle()
    {
        var track = new JsonObject();
        var usual = Chance(50);
        Put(track, "language", usual ? Pick(new[] { "en", "eng", "es-419", "es", "fr" }) : Pick(Languages));
        Put(track, "title", usual ? Pick(new[] { null, "SDH", "Latin American", "Spanish (LATIN American)" }) : Pick(SubtitleTitles));
        Put(track, "embedded_title", Chance(30) ? Pick(SubtitleTitles) : null);
        Put(track, "codec", usual ? Pick(new[] { "srt", "subrip", "pgs" }) : Pick(SubtitleCodecs));
        Put(track, "index", Pick(new long?[] { null, 0, 1, 2, 3, 4 }));
        foreach (var name in new[] { "external", "forced", "default", "hearing_impaired" }) PutFlag(track, name);
        return track;
    }

    private JsonObject Chapter()
    {
        var chapter = new JsonObject();
        Put(chapter, "start_seconds", Pick(Seconds));
        Put(chapter, "title", Pick(new[] { null, "", "Chapter", "日本" }));
        Put(chapter, "thumbnail_url", Pick(new[] { null, "/a.jpg" }));
        return chapter;
    }

    private JsonObject Marker()
    {
        var marker = new JsonObject();
        Put(marker, "start", Pick(Seconds));
        Put(marker, "end", Pick(Seconds));
        return marker;
    }

    /// <summary>The files by edition as the server groups them, with a file it names twice or doesn't list.</summary>
    private JsonArray? Variants(JsonArray versions)
    {
        if (Chance(60)) return null;
        var variants = new JsonArray();
        foreach (var file in versions.OfType<JsonObject>())
        {
            if (Chance(20)) continue;
            var parts = new JsonArray();
            for (var part = 1; part <= (Chance(80) ? 1 : 2); part++)
            {
                var entry = new JsonObject();
                Put(entry, "part_index", Chance(80) ? part : null);
                Put(entry, "versions", new JsonArray(Entry(new JsonObject { ["file_id"] = Chance(90) ? file["file_id"]?.DeepClone() : $"f{random.Next(8)}" })));
                parts.Add(entry);
            }
            var variant = new JsonObject();
            Put(variant, "variant_id", "v" + random.Next(4));
            Put(variant, "edition_key", Chance(80) ? file["edition_key"]?.DeepClone() : Pick(EditionKeys));
            Put(variant, "edition_raw", Pick(new[] { null, "", "Extended Cut" }));
            Put(variant, "parts", parts);
            variants.Add(Entry(variant));
        }
        return variants;
    }

    /// <summary>A saved subtitle choice: mostly of a track that is there, sometimes with one thing changed.</summary>
    public JsonObject Signature(JsonArray versions)
    {
        var tracks = versions.OfType<JsonObject>().Select(file => file["subtitle_tracks"]).OfType<JsonArray>().SelectMany(list => list).OfType<JsonObject>().ToArray();
        var signature = new JsonObject();
        var track = tracks.Length == 0 || Chance(30) ? Subtitle() : Pick(tracks);
        Put(signature, "source", track["external"]?.GetValueKind() == JsonValueKind.True ? Pick(new[] { "external", " External" }) : Pick(new[] { "embedded", null }));
        foreach (var (name, of) in new[] { ("language", "language"), ("codec", "codec"), ("label", "title"), ("forced", "forced"), ("hearing_impaired", "hearing_impaired") })
            if (Chance(85)) signature[name] = track[of]?.DeepClone();
        return signature;
    }

    private JsonArray? Tracks(int most, Func<JsonObject> next)
    {
        if (random.Next(8) == 0) return null;
        var tracks = new JsonArray();
        for (var count = random.Next(most + 1); count > 0; count--) tracks.Add(Entry(next()));
        return tracks;
    }

    /// <summary>An entry of a list, now and then no object at all: it keeps its place.</summary>
    private JsonNode? Entry(JsonObject entry) => random.Next(150) switch { 0 => null, 1 => 7, 2 => "text", 3 => new JsonArray(1), _ => entry };

    private void PutFlag(JsonObject target, string name) => Put(target, name, random.Next(4) switch { 0 => null, 1 => true, _ => false });

    /// <summary>Sets a field; one without a value is null or missing, and any may be of a type the field isn't.</summary>
    private void Put(JsonObject target, string name, JsonNode? value)
    {
        if (value is null && Chance(50)) return;
        target[name] = random.Next(150) switch { 0 => true, 1 => new JsonObject { ["x"] = 1 }, 2 => new JsonArray(), _ => value };
    }
}
