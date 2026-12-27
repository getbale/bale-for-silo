namespace Bale.Core.Connection;

/// <summary>
/// Words for signing out of the open account. Settings › Accounts has the same in native/bale-app (accounts_page/questions.rs).
/// </summary>
public static class AccountsSettings
{
    public const string SignOut = "Sign out";

    public static string SignOutTitle(SavedAccount account) => $"Sign out of {account.DisplayName}?";

    public static bool IsOnlyAccount(SavedAccount account, IReadOnlyList<SavedAccount> accounts) =>
        accounts.Count == 1 && accounts[0].Id == account.Id;

    public static string SignOutMessage(bool onlyAccount) => onlyAccount
        ? "This account and its settings will be removed from this Xbox, along with its server."
        : "This account and its settings will be removed from this Xbox.";
}
