using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// Who used Bale last, as far as this Xbox remembers it (native/bale-app/src/host.rs's <c>LastViewer</c>).
/// </summary>
/// <param name="Profile">The id of the profile that is or was open.</param>
/// <param name="Account">The account's name.</param>
/// <param name="ReadsAccount">The server hasn't said that name yet since Bale started.</param>
/// <param name="IsOfferOpen">The viewer was never asked whether Bale is to open a profile when it starts.</param>
public sealed record LastViewer(string? Profile, string? Account, bool ReadsAccount, bool IsOfferOpen);

/// <summary>What only Who's watching, a profile's form and its pictures need (native/bale-app/src/profiles_page.rs).</summary>
public sealed partial class AppPage
{
    /// <summary>What Who's watching starts with.</summary>
    /// <param name="adds">The viewer chose to add a profile: that comes first.</param>
    /// <param name="sample">Made-up profiles, of which nothing is sent or kept (debug server).</param>
    /// <param name="opensPad">With the PIN pad of the first profile that has one (debug server).</param>
    internal static byte[] ProfilesStart(bool adds, bool sample = false, bool opensPad = false) => Json(json =>
    {
        json.WriteString("page", "profiles");
        json.WriteBoolean("adds", adds);
        json.WriteBoolean("sample", sample);
        json.WriteBoolean("opens_pad", opensPad);
    });

    /// <summary>What New profile and Edit profile start with.</summary>
    /// <param name="profile">The id of the profile to change; null: a new one.</param>
    /// <param name="sample">As for <see cref="ProfilesStart"/>.</param>
    internal static byte[] ProfileEditorStart(string? profile, bool sample = false) => HouseholdStart("profile_editor", profile, sample);

    /// <summary>What Choose a picture starts with. The profile that is filled in is the editor's.</summary>
    /// <param name="profile">The one to begin with when nothing is filled in yet (debug server).</param>
    /// <param name="sample">As for <see cref="ProfilesStart"/>.</param>
    internal static byte[] ProfilePictureStart(string? profile = null, bool sample = false) => HouseholdStart("profile_picture", profile, sample);

    private static byte[] HouseholdStart(string page, string? profile, bool sample) => Json(json =>
    {
        json.WriteString("page", page);
        json.WriteString("profile", profile);
        json.WriteBoolean("sample", sample);
    });

    private static void WriteLastViewer(Utf8JsonWriter json, LastViewer viewer)
    {
        json.WriteStartObject("last_viewer");
        json.WriteString("profile", viewer.Profile);
        json.WriteString("account", viewer.Account);
        json.WriteBoolean("reads_account", viewer.ReadsAccount);
        json.WriteBoolean("is_offer_open", viewer.IsOfferOpen);
        json.WriteEndObject();
    }

    /// <summary>The server said the account's name; null: it has none for it.</summary>
    public void TellAccount(string? username) => Tell("account", json => json.WriteString("username", username));

    /// <summary>All digits of a PIN are in the pad. They are never logged.</summary>
    public void TellPin(string digits) => Tell("pin", json => json.WriteString("digits", digits));
}
