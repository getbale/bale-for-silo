using System.Buffers;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// What each word says to the opening of a film. What the opening makes of it is Rust's (native/bale-core/src/film_opening, and
/// recorded_rules.rs for how it answered the player that was C#).
/// </summary>
public sealed partial class DebugFfmpegInputTuningTests
{
    internal static JsonObject Written(DebugFfmpegInputTuning tuning)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            tuning.WriteOverrides(json);
            json.WriteEndObject();
        }
        return JsonNode.Parse(buffer.WrittenSpan)!.AsObject();
    }

    private static DebugFfmpegInputTuning Tuned(string key, string word)
    {
        Assert.True(DebugFfmpegInputTuning.TrySet(new Dictionary<string, string> { [key] = word }, out var tuning), $"{key}={word}");
        return tuning;
    }

    [Theory]
    [InlineData("decoder", "auto", "decoder", "\"auto\"")]
    [InlineData("decoder", "system", "decoder", "\"system\"")]
    [InlineData("decoder", "software", "decoder", "\"software\"")]
    [InlineData("grain", "dav1d", "film_grain", "\"dav1d\"")]
    [InlineData("grain", "on", "film_grain", "\"dav1d\"")]
    [InlineData("grain", "d3d11", "film_grain", "\"gpu_d3d11\"")]
    [InlineData("grain", "off", "film_grain", "\"off\"")]
    [InlineData("hdr", "on", "hdr", "true")]
    [InlineData("hdr", "off", "hdr", "false")]
    [InlineData("pool", "stream", "pool_from_stream", "true")]
    [InlineData("pool", "ffmpeg", "pool_from_stream", "false")]
    [InlineData("white", "120", "sdr_white_nits", "120")]
    [InlineData("ahead", "12", "decode_ahead_frames", "12")]
    [InlineData("delay", "3", "dav1d_max_frame_delay", "3")]
    [InlineData("prio", "1", "decode_thread_priority", "1")]
    [InlineData("threads", "4", "decoder_threads", "4")]
    [InlineData("maxres", "1", "decoder_max_resolution", "1")]
    [InlineData("dpb", "3", "decoder_max_dpb", "3")]
    [InlineData("fastseek", "on", "fast_seek", "true")]
    [InlineData("fastseek", "off", "fast_seek", "false")]
    [InlineData("openat", "window", "open_at", "\"window\"")]
    [InlineData("openat", "exact", "open_at", "\"exact\"")]
    [InlineData("openat", "seek", "open_at", "\"seek\"")]
    [InlineData("openat", "off", "open_at", "\"off\"")]
    [InlineData("readahead", "on", "read_ahead", "true")]
    [InlineData("readahead", "off", "read_ahead", "false")]
    [InlineData("readsize", "65536", "read_size", "65536")]
    [InlineData("buffer", "77", "buffer_ms", "77")]
    [InlineData("startstack", "20", "start_stack", "20")]
    [InlineData("dolbysys", "on", "dolby_route", "1")]
    [InlineData("dolbysys", "off", "dolby_route", "0")]
    [InlineData("dolbysys", "auto", "dolby_route", "2")]
    [InlineData("dolbylevel", "on", "dolby_level_match", "true")]
    [InlineData("dolbylevel", "off", "dolby_level_match", "false")]
    [InlineData("dolbytype", "1", "dolby_uniform_type", "1")]
    [InlineData("dolbytype", "off", "dolby_uniform_type", "0")]
    public void AWordIsWrittenAndItsDefaultLeavesItOut(string key, string word, string name, string value)
    {
        Assert.Equal(value, Written(Tuned(key, word))[name]?.ToJsonString());
        Assert.False(Written(Tuned(key, "default")).ContainsKey(name));
    }

    /// <summary>These are always written: a release is what they are without a word.</summary>
    [Theory]
    [InlineData("swfallback", "on", "software_fallback", "true", "false")]
    [InlineData("d3d12probe", "on", "d3d12_probe", "true", "false")]
    [InlineData("codecpar", "on", "codec_par", "true", "false")]
    [InlineData("switchinplace", "off", "audio_switch_in_place_off", "true", "false")]
    [InlineData("pcmtype", "off", "pcm_uniform_type_off", "true", "false")]
    [InlineData("truehd", "off", "truehd_off", "true", "false")]
    [InlineData("flac", "off", "flac_off", "true", "false")]
    [InlineData("demux", "off", "demux", "\"off\"", "\"play\"")]
    [InlineData("demux", "shadow", "demux", "\"shadow\"", "\"play\"")]
    [InlineData("demux", "packets", "demux", "\"packets\"", "\"play\"")]
    [InlineData("opus", "on", "decoders_on", "[\"opus\"]", "[]")]
    [InlineData("vorbis", "on", "decoders_on", "[\"vorbis\"]", "[]")]
    [InlineData("dvdsub", "on", "decoders_on", "[\"dvdsub\"]", "[]")]
    [InlineData("dvbsub", "on", "decoders_on", "[\"dvbsub\"]", "[]")]
    [InlineData("alac", "on", "decoders_on", "[\"alac\"]", "[]")]
    [InlineData("mp2", "on", "decoders_on", "[\"mp2\"]", "[]")]
    [InlineData("pcm", "on", "decoders_on", "[\"pcm\"]", "[]")]
    [InlineData("swr", "on", "decoders_on", "[\"swr\"]", "[]")]
    public void ASwitchIsWrittenEitherWay(string key, string word, string name, string value, string release)
    {
        Assert.Equal(value, Written(Tuned(key, word))[name]?.ToJsonString());
        Assert.Equal(release, Written(Tuned(key, "default"))[name]?.ToJsonString());
    }

    [Fact]
    public void AToneMapAndTheColoursNeedAnAutomaticDecoder()
    {
        var tuning = new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.Auto, ToneMap: DebugToneMap.Hable, ColorInfo: true);
        Assert.Equal("\"hable\"", Written(tuning)["tone_map"]?.ToJsonString());
        Assert.Equal("true", Written(tuning)["color_info"]?.ToJsonString());
        var none = Written(new());
        Assert.False(none.ContainsKey("tone_map") || none.ContainsKey("color_info"));
    }
}
