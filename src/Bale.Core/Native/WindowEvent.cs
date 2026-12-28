using System.Buffers;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Playback;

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

    /// <summary>The server ended the open login.</summary>
    public static byte[] LoginOver() => Json("login_over");

    public static byte[] LeftForeground() => Json("left_foreground");

    /// <summary>The server said whether the profile that was closed last may be opened again.</summary>
    public static byte[] ClosedProfileChecked(bool isValid) => Json("closed_profile_checked", json => json.WriteBoolean("is_valid", isValid));

    /// <summary>The viewer stays in Bale.</summary>
    public static byte[] LeaveDeclined() => Json("leave_declined");

    /// <param name="removesServer">Whether the server goes too; null: the viewer stays signed in.</param>
    public static byte[] SignOutAnswered(bool? removesServer) => Json("sign_out_answered", json =>
    {
        if (removesServer is { } removes) json.WriteBoolean("removes_server", removes);
        else json.WriteNull("removes_server");
    });

    public static byte[] SignedOut() => Json("signed_out");

    /// <summary>Signing out of one of the saved accounts is over.</summary>
    /// <param name="wasOpen">It was the account that is open.</param>
    public static byte[] AccountSignedOut(bool isDone, bool wasOpen) => Json("account_signed_out", json =>
    {
        json.WriteBoolean("is_done", isDone);
        json.WriteBoolean("was_open", wasOpen);
    });

    /// <summary>What a card of this page plays is read, and the player is ready to open with it.</summary>
    public static byte[] PlayReady(ulong page) => Json("play_ready", json => json.WriteNumber("page", page));

    /// <summary>What the player leaves for a series' page. Null: what it left before counts no more.</summary>
    public static byte[] Played(SeriesPlaybackReturn? series) => Json("played", json =>
    {
        if (series is null)
        {
            json.WriteNull("series");
            return;
        }
        json.WriteStartObject("series");
        json.WriteString("series_id", series.SeriesId);
        json.WriteString("episode_id", series.EpisodeId);
        json.Number("season", series.SeasonNumber);
        json.Number("finished", series.UnresolvedFinishedEpisodeNumber);
        json.WriteEndObject();
    });

    /// <summary>All the choices of tracks that the players since the last title's page saved.</summary>
    public static byte[] TracksSaved(PlayerTrackChoiceReturn tracks) => Json("tracks_saved", json =>
        json.Record("tracks", new(tracks.OwnerId, tracks.Audio, tracks.Subtitle), BaleCoreJson.Default.PlayerTrackChoiceReturnDto));

    /// <summary>The player has stopped, and goes back to where it was opened from.</summary>
    public static byte[] PlayerLeft() => Json("player_left");

    /// <summary>The player that was made ready takes the place of the one on screen.</summary>
    public static byte[] NextEpisode() => Json("next_episode");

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
