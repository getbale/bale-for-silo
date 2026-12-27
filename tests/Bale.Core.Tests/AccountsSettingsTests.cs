using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class AccountsSettingsTests
{
    private static readonly SavedAccount Account = new("one", "second", "key-one", Username: "viewer");

    [Fact]
    public void SigningOutRemovesTheServerOnlyWhenTheTargetIsItsOnlyAccount()
    {
        var other = Account with { Id = "two", NeedsSignIn = true };
        Assert.True(AccountsSettings.IsOnlyAccount(Account, [Account]));
        Assert.False(AccountsSettings.IsOnlyAccount(Account, []));
        Assert.False(AccountsSettings.IsOnlyAccount(Account, [other]));
        Assert.False(AccountsSettings.IsOnlyAccount(Account, [Account, other]));
        Assert.Contains("along with its server", AccountsSettings.SignOutMessage(true));
        Assert.DoesNotContain("server", AccountsSettings.SignOutMessage(false));
    }
}
