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

/// <summary>What only Who's watching needs (native/bale-app/src/profiles_page.rs).</summary>
public sealed partial class AppPage
{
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
}
