using System.Buffers;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// What the host tells the window that Rust draws in (native/bale-app/src/navigation's <c>Event</c>), as the JSON that
/// <c>bale_app_window_tell</c> takes. The same samples hold both sides to it (AppWindowTests).
/// </summary>
public static class WindowEvent
{
    /// <summary>The app was launched.</summary>
    public static byte[] Start() => Json("start");

    /// <summary>The player has stopped, and goes back to where it was opened from.</summary>
    public static byte[] PlayerLeft() => Json("player_left");

    /// <summary>Opens what the debug server has made ready in the player's place: a release build doesn't know it.</summary>
    public static byte[] DebugPlayer() => Json("debug_player");

    private static byte[] Json(string what)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("event", what);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}
