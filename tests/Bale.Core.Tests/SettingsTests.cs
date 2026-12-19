using Bale.Core.Api.Models;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class SettingsTests
{
    [Fact]
    public void AccountPayloadUsesProfileNameAndAdministratorRole()
    {
        var account = new Account { Username = "Household", Role = Account_role.Admin };
        Assert.Equal(new SettingsAccount("Viewer", "Administrator"), SettingsAccount.From(account, "Viewer"));
        account.Role = Account_role.User;
        Assert.Equal(new SettingsAccount("Viewer", "Household"), SettingsAccount.From(account, "Viewer"));
    }

    [Fact]
    public void AccountPayloadHasOfflineAndMissingIdentityFallbacks()
    {
        Assert.Equal(new SettingsAccount("Viewer", "Cached account"), SettingsAccount.From(null, "Viewer", "Cached account"));
        Assert.Equal(new SettingsAccount("Account", "Account"), SettingsAccount.From(new Account { Username = "Account" }, " "));
        Assert.Equal(new SettingsAccount("Silo", "Signed in"), SettingsAccount.From(null, null));
    }
}
