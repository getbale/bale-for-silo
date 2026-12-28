using System.Buffers;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// What the system says of the app, and what became of what the host does about it (native/bale-app/src/coming_back.rs's
/// <c>Event</c>), as the JSON that <c>bale_app_window_system</c> takes. The same samples hold both sides to it (AppWindowTests).
/// </summary>
public static class SystemEvent
{
    /// <summary>Another app is in front.</summary>
    /// <param name="leave">The number under which the system waits for the app.</param>
    public static byte[] EnteredBackground(ulong leave) => OfLeave("entered_background", leave);

    /// <param name="leave">The number under which the system waits for the app.</param>
    /// <param name="timeLeft">How long it does.</param>
    public static byte[] Suspending(ulong leave, TimeSpan timeLeft) => Json("suspending", json =>
    {
        json.WriteNumber("leave", leave);
        json.WriteNumber("time_left_ms", (ulong)Math.Max(0, timeLeft.TotalMilliseconds));
    });

    /// <summary>The app runs again, and may still be off screen.</summary>
    public static byte[] Resuming(bool isVisible) => Json("resuming", json => json.WriteBoolean("is_visible", isVisible));

    /// <summary>The app is in front again.</summary>
    public static byte[] LeftBackground() => Json("left_background");

    public static byte[] Visible(bool isVisible) => Json("visible", json => json.WriteBoolean("is_visible", isVisible));

    public static byte[] PlayerClosed(ulong leave) => OfLeave("player_closed", leave);

    /// <summary>What the last film left in .NET's memory is freed, or it took too long.</summary>
    public static byte[] Collected(ulong leave) => OfLeave("collected", leave);

    private static byte[] OfLeave(string name, ulong leave) => Json(name, json => json.WriteNumber("leave", leave));

    private static byte[] Json(string name, Action<Utf8JsonWriter>? write = null)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("event", name);
            write?.Invoke(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}
