using System.Text.Json;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>What the pages about the servers and accounts on this Xbox start with and are told (native/bale-app's host.rs).</summary>
public sealed partial class AppPage
{
    internal static byte[] AccountsStart() => Json(json => json.WriteString("page", "accounts"));

    /// <summary>Makes Settings › Accounts.</summary>
    public static AppPage Accounts() => BaleCoreApi.CreatePageOfNobody(AccountsStart());

    internal static byte[] ChangeAccountStart() => Json(json => json.WriteString("page", "change_account"));

    /// <summary>Makes Change account.</summary>
    public static AppPage ChangeAccount() => BaleCoreApi.CreatePageOfNobody(ChangeAccountStart());

    private static void WriteSaved(Utf8JsonWriter json, SavedServerState saved)
    {
        json.WriteStartObject("saved");
        BaleCoreConnection.WriteStateMembers(json, saved);
        json.WriteEndObject();
    }

    /// <summary>The servers and accounts on this Xbox are others now.</summary>
    public void TellSaved(SavedServerState saved) => Tell("saved", json => BaleCoreConnection.WriteStateMembers(json, saved));

    /// <summary>What the page asked for of a server or an account is over, and the page stays.</summary>
    public void TellAccountsChanged(SavedServerState saved, bool isDone)
    {
        TellSaved(saved);
        Tell("accounts_changed", json => json.WriteBoolean("is_done", isDone));
    }
}
