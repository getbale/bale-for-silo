using System.Buffers;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// What the host answers when the window that Rust draws in asks it something: what came of a call
/// (native/bale-app/src/navigation/host.rs's <c>Answer</c>), and whether a setting is kept. How a page goes on screen is
/// <see cref="AppPage.Attach"/>. The same samples hold both sides to it (AppWindowTests).
/// </summary>
public static class WindowAnswer
{
    /// <summary>There was nothing to do, or it went wrong.</summary>
    public static byte[] NotDone { get; } = Json(_ => { });

    /// <summary>For a call that only says whether something is so, too.</summary>
    public static byte[] Done(bool isDone = true) => isDone ? Json(json => json.WriteBoolean("is_done", true)) : NotDone;

    /// <summary>Whether subtitles look as the console's captions (window/host.rs's <c>MatchedCaptions</c>).</summary>
    /// <param name="isOn">What counts now, kept or not.</param>
    public static byte[] MatchedCaptions(bool isKept, bool isOn) => Json(json =>
    {
        json.WriteBoolean("is_kept", isKept);
        json.WriteBoolean("is_on", isOn);
    });

    private static byte[] Json(Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            write(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}
