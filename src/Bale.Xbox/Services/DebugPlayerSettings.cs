#if DEBUG_SERVER
using System.Buffers;
using System.Text.Json;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug server's switches that are kept here, as the player takes them (native/bale-app/src/player_host/debug.rs's
/// <c>HostSettings</c>). An attempt goes by those of its beginning.
/// </summary>
internal static class DebugPlayerSettings
{
    internal static byte[] Read()
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteBoolean("forces_ffmpeg", DebugFfmpegPlayback.Mode == "direct");
            json.WriteBoolean("is_ffmpeg_off", DebugFfmpegPlayback.Mode == "off");
            json.WriteStartArray("stage_output");
            json.WriteNumberValue(DebugToneMapSwitches.OutputWidth);
            json.WriteNumberValue(DebugToneMapSwitches.OutputHeight);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}
#endif
