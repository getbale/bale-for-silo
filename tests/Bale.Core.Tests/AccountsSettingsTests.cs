using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class AccountsSettingsTests
{
    private static readonly SavedServer First = new("first", "https://first.example", "Primary server");
    private static readonly SavedServer Second = new("second", "https://second.example", "Other server");
    private static readonly SavedAccount Account = new("one", Second.Id, "key-one", Username: "viewer");

    [Theory]
    [InlineData("", "?")]
    [InlineData("   ", "?")]
    [InlineData("  viewer  ", "V")]
    [InlineData("🌙 sky", "🌙")]
    public void InitialUsesTheFirstTextElementOrFallback(string name, string expected) =>
        Assert.Equal(expected, AccountsSettings.AccountInitial(name));

    [Fact]
    public void EntryPrefersAnAccountEvenIfTheFirstServerHasNone()
    {
        var secondAccount = Account with { Id = "two" };
        Assert.Equal(AccountsSettings.AccountKey(Account),
            AccountsSettings.EntryKey([new(First, []), new(Second, [Account, secondAccount])]));
        Assert.Equal(AccountsSettings.AddAccountKey(First), AccountsSettings.EntryKey([new(First, []), new(Second, [])]));
        Assert.Equal(AccountsSettings.AddServerKey, AccountsSettings.EntryKey([]));
    }

    [Theory]
    [InlineData(null, false, "")]
    [InlineData(0, false, "0 profiles")]
    [InlineData(1, false, "1 profile")]
    [InlineData(2, false, "2 profiles")]
    [InlineData(2, true, "Sign in again")]
    public void AccountValueShowsKnownProfileCountOrExpiredSignIn(int? count, bool expired, string expected) =>
        Assert.Equal(expected, AccountsSettings.AccountValue(Account with { ProfileCount = count, NeedsSignIn = expired }));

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

    [Fact]
    public void ServerRemovalNamesEveryAccountIncludingExpiredOnes()
    {
        var expired = Account with { Id = "two", Username = "guest", NeedsSignIn = true };
        Assert.Equal("Remove Other server?", AccountsSettings.RemoveServerTitle(Second));
        Assert.Equal("This server will be removed from this Xbox.", AccountsSettings.RemoveServerMessage([]));
        Assert.EndsWith("\nviewer", AccountsSettings.RemoveServerMessage([Account]));
        Assert.EndsWith("\nviewer\nguest", AccountsSettings.RemoveServerMessage([Account, expired]));
    }
}
