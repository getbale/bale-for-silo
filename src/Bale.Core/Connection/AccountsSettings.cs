using System.Globalization;

namespace Bale.Core.Connection;

/// <summary>
/// Words for signing out of the open account, and Change account's places. Settings › Accounts has the same in
/// native/bale-app (saved_accounts.rs, accounts_page).
/// </summary>
public static class AccountsSettings
{
    public const string SignOut = "Sign out";

    public const string AddServerKey = "add-server";
    public static string AccountKey(SavedAccount account) => $"account/{account.Id}";
    public static string AddAccountKey(SavedServer server) => $"add-account/{server.Id}";
    public static string ServerKey(SavedServer server) => $"server/{server.Id}";

    /// <summary>
    /// Change account's focus as a key, since signing in on a server puts that server first: a server in the rail (row
    /// -1; after the last one, "Add a server") or a row of its accounts (after the last one, "Add an account").
    /// </summary>
    public static string PlaceKey(IReadOnlyList<AccountServerGroup> groups, int category, int row)
    {
        if (category < 0 || category >= groups.Count) return AddServerKey;
        var (server, accounts) = groups[category];
        return row < 0 ? ServerKey(server) : row < accounts.Count ? AccountKey(accounts[row]) : AddAccountKey(server);
    }

    /// <summary>Where <see cref="PlaceKey"/>'s <paramref name="key"/> is now; null when that server or account is gone.</summary>
    public static (int Category, int Row)? PlaceOf(IReadOnlyList<AccountServerGroup> groups, string? key)
    {
        for (var category = 0; category <= groups.Count; category++)
        {
            var last = category < groups.Count ? groups[category].Accounts.Count : -1;
            for (var row = -1; row <= last; row++)
                if (PlaceKey(groups, category, row) == key) return (category, row);
        }
        return null;
    }

    public static string AccountInitial(string displayName) => displayName.Trim() is { Length: > 0 } name
        ? StringInfo.GetNextTextElement(name).ToUpperInvariant() : "?";

    public static string SignOutTitle(SavedAccount account) => $"Sign out of {account.DisplayName}?";

    public static bool IsOnlyAccount(SavedAccount account, IReadOnlyList<SavedAccount> accounts) =>
        accounts.Count == 1 && accounts[0].Id == account.Id;

    public static string SignOutMessage(bool onlyAccount) => onlyAccount
        ? "This account and its settings will be removed from this Xbox, along with its server."
        : "This account and its settings will be removed from this Xbox.";
}
