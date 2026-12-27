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
    public void ChangeAccountsPlaceFollowsItsServerIntoAnotherOrder()
    {
        var secondAccount = Account with { Id = "two" };
        AccountServerGroup first = new(First, []), second = new(Second, [Account, secondAccount]);
        AccountServerGroup[] before = [first, second], after = [second, first];
        // A server, each of its accounts and "Add an account"; the server without accounts has only the last.
        (int Category, int Row)[] places = [(0, -1), (0, 0), (1, -1), (1, 0), (1, 1), (1, 2)];
        foreach (var (category, row) in places)
        {
            var key = AccountsSettings.PlaceKey(before, category, row);
            Assert.Equal((category, row), AccountsSettings.PlaceOf(before, key));
            Assert.Equal((1 - category, row), AccountsSettings.PlaceOf(after, key));
        }
        // "Add a server" stays after the last one, however many there are.
        Assert.Equal((2, -1), AccountsSettings.PlaceOf(after, AccountsSettings.PlaceKey(before, 2, -1)));
        Assert.Equal((0, -1), AccountsSettings.PlaceOf([], AccountsSettings.PlaceKey(before, 2, -1)));
        Assert.Null(AccountsSettings.PlaceOf([first], AccountsSettings.PlaceKey(before, 1, 0)));
        Assert.Null(AccountsSettings.PlaceOf(before, null));
    }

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
