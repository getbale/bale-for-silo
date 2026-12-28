#if DEBUG_SERVER
using System.Buffers;
using System.Text.Json;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug server's switches that are kept here, as the player takes them (native/bale-app/src/player_host/debug.rs's
/// <c>Settings</c>). An attempt goes by those of its beginning.
/// </summary>
internal static class DebugPlayerSettings
{
    internal static byte[] Read()
    {
        var (_, _, fallback, failed, _) = DebugRav1gLog.Snapshot();
        return Write(DebugFfmpegInputTuning.Current, failed ?? fallback);
    }

    /// <param name="rav1gTrouble">What rav1g said of the last film that it couldn't decode.</param>
    internal static byte[] Write(DebugFfmpegInputTuning tuning, string? rav1gTrouble)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteBoolean("matches_frame_rate", DebugDisplayMatch.Enabled);
            json.WriteBoolean("forces_ffmpeg", DebugFfmpegPlayback.Mode == "direct");
            WriteClaims(json);
            json.WriteStartObject("overrides");
            tuning.WriteOverrides(json);
            json.WriteEndObject();
            WriteTuning(json, tuning);
            if (rav1gTrouble is not null) json.WriteString("rav1g_trouble", rav1gTrouble);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }

    private static void WriteClaims(Utf8JsonWriter json)
    {
        json.WriteStartObject("claims");
        json.WriteNumber("av1_max_height", DebugAv1ClaimSwitch.MaxHeight);
        json.WriteBoolean("claims_4k_with_dav1d", DebugAv1ClaimSwitch.Dav1dToo);
        json.WriteString("av1_decoder", DebugAv1DecoderSwitch.Mode);
        json.WriteBoolean("has_display_output", DebugRav1gTuning.DisplayOutputOn);
        json.WriteBoolean("pretends_hdr", DebugHdrPlayback.Pretend);
        json.WriteBoolean("is_ffmpeg_off", DebugFfmpegPlayback.Mode == "off");
        json.WriteEndObject();
    }

    private static void WriteTuning(Utf8JsonWriter json, DebugFfmpegInputTuning tuning)
    {
        json.WriteStartObject("tuning");
        json.WriteBoolean("keeps_dolby_open", tuning.DolbyReopenOff);
        json.WriteBoolean("frame_log", DebugFrameLogSwitch.Enabled);
        json.WriteString("decoder", tuning.DecoderOverride);
        json.WriteString("tone_map", tuning.ToneMapOverride);
        json.WriteString("color_info", tuning.ColorInfoOverride);
        if (tuning.Prefetch is { } blocks) json.WriteNumber("older_reader", blocks);
        json.WriteEndObject();
    }
}
#endif
