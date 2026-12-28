#if DEBUG_SERVER
using System.Text.Json;

namespace Bale.Xbox.Services;

internal static class DebugFilmOverrides
{
    /// <summary>
    /// The attempt's tuning and the switches that hold for the next open, as Rust takes them
    /// (native/bale-core/src/film_opening/overrides.rs). What isn't overridden is left out.
    /// </summary>
    internal static void WriteOverrides(this DebugFfmpegInputTuning tuning, Utf8JsonWriter json)
    {
        WriteVideo(tuning, json);
        WriteReading(tuning, json);
        WriteAudio(tuning, json);
        WriteSwitches(json);
    }

    private static void WriteVideo(DebugFfmpegInputTuning tuning, Utf8JsonWriter json)
    {
        Word(json, "decoder", tuning.Decoder switch
        {
            DebugFfmpegDecoder.Auto => "auto",
            DebugFfmpegDecoder.System => "system",
            DebugFfmpegDecoder.Software => "software",
            _ => null,
        });
        Word(json, "tone_map", tuning.ToneMap is null ? null : tuning.ToneMapOverride);
        Word(json, "film_grain", tuning.FilmGrain switch
        {
            DebugFilmGrain.Dav1d => "dav1d",
            DebugFilmGrain.Off => "off",
            DebugFilmGrain.GpuD3d11 => "gpu_d3d11",
            _ => null,
        });
        Flag(json, "color_info", tuning.ColorInfo);
        Flag(json, "hdr", tuning.HdrSupport);
        Flag(json, "pool_from_stream", tuning.DecoderPoolFromStream);
        Number(json, "sdr_white_nits", tuning.SdrWhiteNits);
        Number(json, "decode_ahead_frames", tuning.DecodeAheadFrames);
        Number(json, "dav1d_max_frame_delay", tuning.Dav1dMaxFrameDelay);
        Number(json, "decode_thread_priority", tuning.DecodeThreadPriority);
        Number(json, "decoder_threads", tuning.DecoderThreads);
        Number(json, "decoder_max_resolution", tuning.DecoderUseMaxResolution);
        Number(json, "decoder_max_dpb", tuning.DecoderMaxDpbCount);
        json.WriteBoolean("software_fallback", tuning.SoftwareFallback);
        json.WriteBoolean("d3d12_probe", tuning.D3d12Probe);
        json.WriteBoolean("codec_par", tuning.CodecPar);
    }

    private static void WriteReading(DebugFfmpegInputTuning tuning, Utf8JsonWriter json)
    {
        Flag(json, "fast_seek", tuning.FastSeek);
        Word(json, "open_at", tuning.OpenAt?.ToString().ToLowerInvariant());
        Flag(json, "read_ahead", tuning.ReadAhead);
        Number(json, "read_size", tuning.ReadSize);
        Number(json, "buffer_ms", tuning.BufferMs);
        Number(json, "start_stack", tuning.StartStack);
        json.WriteString("demux", tuning.DemuxOff ? "off" : tuning.DemuxPackets ? "packets" : tuning.DemuxShadow ? "shadow" : "play");
    }

    private static void WriteAudio(DebugFfmpegInputTuning tuning, Utf8JsonWriter json)
    {
        Number(json, "dolby_route", (int?)tuning.DolbyRoute);
        Flag(json, "dolby_level_match", tuning.DolbyLevelMatch);
        json.WriteBoolean("audio_switch_in_place_off", tuning.AudioSwitchInPlaceOff);
        Number(json, "dolby_uniform_type", tuning.DolbyUniformType);
        json.WriteBoolean("pcm_uniform_type_off", tuning.PcmUniformTypeOff);
        json.WriteBoolean("truehd_off", tuning.TrueHdDecoderOff);
        json.WriteBoolean("flac_off", tuning.FlacDecoderOff);
        json.WriteStartArray("decoders_on");
        foreach (var (word, isOn) in new[]
        {
            ("opus", tuning.OpusDecoder), ("vorbis", tuning.VorbisDecoder), ("dvdsub", tuning.DvdSubDecoder),
            ("dvbsub", tuning.DvbSubDecoder), ("alac", tuning.AlacDecoder), ("mp2", tuning.Mp2Decoder), ("pcm", tuning.PcmDecoder),
            ("swr", tuning.SwrConverter),
        })
            if (isOn) json.WriteStringValue(word);
        json.WriteEndArray();
    }

    private static void WriteSwitches(Utf8JsonWriter json)
    {
        json.WriteStartArray("rav1g");
        foreach (var (key, value) in DebugRav1gTuning.Options())
        {
            json.WriteStartArray();
            json.WriteStringValue(key);
            json.WriteStringValue(value);
            json.WriteEndArray();
        }
        json.WriteEndArray();
        json.WriteStartArray("tone_map_words");
        foreach (var word in (Environment.GetEnvironmentVariable("BALE_TONEMAP_DEBUG") ?? "").Split(',', StringSplitOptions.RemoveEmptyEntries))
            json.WriteStringValue(word);
        json.WriteEndArray();
        json.WriteStartArray("stage_output");
        json.WriteNumberValue(DebugToneMapSwitches.OutputWidth);
        json.WriteNumberValue(DebugToneMapSwitches.OutputHeight);
        json.WriteEndArray();
        json.WriteString("output_depth", DebugOutputDepthSwitch.Mode);
        if (DebugEngineTargetSwitch.Code is not { } code) return;
        json.WriteStartObject("engine_target");
        json.WriteNumber("code", code);
        json.WriteString("name", DebugEngineTargetSwitch.Mode);
        json.WriteEndObject();
    }

    private static void Word(Utf8JsonWriter json, string name, string? word)
    {
        if (word is not null) json.WriteString(name, word);
    }

    private static void Flag(Utf8JsonWriter json, string name, bool? flag)
    {
        if (flag is { } on) json.WriteBoolean(name, on);
    }

    private static void Number(Utf8JsonWriter json, string name, int? number)
    {
        if (number is { } value) json.WriteNumber(name, value);
    }
}
#endif
