using System.Globalization;

namespace Bale.Core.Connection;

/// <summary>Row labels and confirmation copy for Settings › Accounts (ui-pages.md B.2 item 8).</summary>
public static class AccountsSettings
{
    public const string SignInAgain = "Sign in again";
    public const string SignOut = "Sign out";
    public const string RemoveServer = "Remove server";
    public const string AddServer = "Add a server";

    public const string AccountDescription = "Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too.";
    public const string ExpiredAccountDescription = "Sign in again to use this account, or sign out to remove it from this Xbox.";
    public const string AddAccountDescription = "Sign in to another account on this server.";
    public const string RemoveServerDescription = "Remove this server from this Xbox and sign out of its accounts.";
    public const string AddServerDescription = "Connect this Xbox to another Silo server.";

    public const string AddServerKey = "add-server";
    public static string AccountKey(SavedAccount account) => $"account/{account.Id}";
    public static string AddAccountKey(SavedServer server) => $"add-account/{server.Id}";
    public static string RemoveServerKey(SavedServer server) => $"remove/{server.Id}";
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

    public static string EntryKey(IReadOnlyList<AccountServerGroup> groups)
    {
        foreach (var group in groups)
            if (group.Accounts.FirstOrDefault() is { } account) return AccountKey(account);
        return groups.Count > 0 ? AddAccountKey(groups[0].Server) : AddServerKey;
    }

    // TVAccountsSettingsView uses the cached count. Old records can lack one until profiles are fetched.
    public static string AccountValue(SavedAccount account) => account.NeedsSignIn ? SignInAgain
        : account.ProfileCount is { } count
            ? string.Format(CultureInfo.CurrentCulture, count == 1 ? "{0:N0} profile" : "{0:N0} profiles", count)
            : string.Empty;

    public static string AccountInitial(string displayName) => displayName.Trim() is { Length: > 0 } name
        ? StringInfo.GetNextTextElement(name).ToUpperInvariant() : "?";

    public static string AddAccountLabel(SavedServer server) => $"Add an account on {server.DisplayName}";
    public static string ExpiredTitle(SavedAccount account) => $"Sign in again as {account.DisplayName}?";
    public static string SignOutTitle(SavedAccount account) => $"Sign out of {account.DisplayName}?";
    public static string RemoveServerTitle(SavedServer server) => $"Remove {server.DisplayName}?";

    public static bool IsOnlyAccount(SavedAccount account, IReadOnlyList<SavedAccount> accounts) =>
        accounts.Count == 1 && accounts[0].Id == account.Id;

    public static string SignOutMessage(bool onlyAccount) => onlyAccount
        ? "This account and its settings will be removed from this Xbox, along with its server."
        : "This account and its settings will be removed from this Xbox.";

    public static string RemoveServerMessage(IReadOnlyList<SavedAccount> accounts)
    {
        const string leaves = "This server will be removed from this Xbox.";
        return accounts.Count == 0 ? leaves
            : leaves + "\n\nAccounts that will be signed out:\n" + string.Join("\n", accounts.Select(account => account.DisplayName));
    }
}
