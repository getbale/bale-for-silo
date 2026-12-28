using System.Buffers;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>What the debug server's sign-in shows first (native/bale-app's <c>sign_in_page::Sample</c>).</summary>
public enum SignInSample { Address, Consent, Nearby, Code, Expired, Password }

/// <summary>
/// What the host tells the window that Rust draws in (native/bale-app/src/navigation's <c>Event</c>), as the JSON that
/// <c>bale_app_window_tell</c> takes. The same samples hold both sides to it (AppWindowTests).
/// </summary>
public static class WindowEvent
{
    /// <summary>The app was launched.</summary>
    public static byte[] Start() => Json("start");

    /// <summary>The viewer stays in Bale.</summary>
    public static byte[] LeaveDeclined() => Json("leave_declined");

    /// <param name="removesServer">Whether the server goes too; null: the viewer stays signed in.</param>
    public static byte[] SignOutAnswered(bool? removesServer) => Json("sign_out_answered", json =>
    {
        if (removesServer is { } removes) json.WriteBoolean("removes_server", removes);
        else json.WriteNull("removes_server");
    });

    /// <summary>The player has stopped, and goes back to where it was opened from.</summary>
    public static byte[] PlayerLeft() => Json("player_left");

    // Only for the debug server: a release build doesn't know these.

    /// <summary>Opens a title, whatever is on screen.</summary>
    public static byte[] DebugTitle(string id) => Json("debug_title", json => json.WriteString("id", id));

    /// <summary>Opens the player that was made ready.</summary>
    public static byte[] DebugPlayer() => Json("debug_player");

    public static byte[] DebugHome() => Json("debug_home");

    /// <summary>Opens a page with made-up content.</summary>
    /// <param name="write">Writes what else belongs to it.</param>
    public static byte[] DebugPreview(string of, Action<Utf8JsonWriter>? write = null) => Json("debug_preview", json =>
    {
        json.WriteStartObject("preview");
        json.WriteString("of", of);
        write?.Invoke(json);
        json.WriteEndObject();
    });

    /// <summary>Sign-in with made-up servers, of which none is asked anything.</summary>
    public static byte[] DebugSignInPreview(SignInSample sample) =>
        DebugPreview("sign_in", json => json.WriteString("sample", JsonNamingPolicy.SnakeCaseLower.ConvertName(sample.ToString())));

    /// <summary>Change account hears that another account couldn't be opened.</summary>
    public static byte[] DebugFailAccountChange() => Json("debug_fail_account_change");

    public static byte[] DebugClosePreviews() => Json("debug_close_previews");

    private static byte[] Json(string what, Action<Utf8JsonWriter>? write = null)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("event", what);
            write?.Invoke(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }
}
