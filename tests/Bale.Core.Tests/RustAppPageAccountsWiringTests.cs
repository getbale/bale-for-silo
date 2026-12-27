namespace Bale.Core.Tests;

/// <summary>
/// What the app does for the pages about the servers and accounts on this Xbox (native/bale-app's accounts_page, which has the
/// tests of the page itself). RustAppPage compiles only on Windows, so it is pinned by source here.
/// </summary>
public class RustAppPageAccountsWiringTests
{
    private static readonly string Page = Read("RustAppPage.Accounts.cs");

    [Theory]
    [InlineData("open_account")]
    [InlineData("add_account")]
    [InlineData("sign_in_again")]
    [InlineData("sign_out_account")]
    [InlineData("remove_server")]
    [InlineData("add_server")]
    [InlineData("read_profile_counts")]
    [InlineData("notice")]
    [InlineData("leave_app")]
    public void EveryRequestIsAnswered(string request) => Assert.Contains($"case \"{request}\"", Page);

    /// <summary>Back from the sign-in leads to the page that opened it, and no further: the rest was the old account's.</summary>
    [Fact]
    public void ASwitchLeavesNoPageOfTheOldAccountBehind()
    {
        InOrder(Section(Page, "private void SignIn(", "private async Task SignOutAccountAsync("),
            "if (!SwitchTo(entry, servers, server, account)) return;", "Frame.BackStack.Clear();",
            "Frame.Navigate(typeof(MainPage), MainPage.AccountSignIn);");
        InOrder(Section(Page, "private static bool SwitchTo(", "private void SignIn("),
            "servers.ActiveAccount?.Id == account) return true;", "Session.SwitchAccount(server, account);", "return true;", "isDone: false", "return false;");
    }

    /// <summary>The open account's picker is the one that opened Change account, if it did; another account's comes with its login.</summary>
    [Fact]
    public void AnAccountThatIsOpenGoesToItsPickerAndAnotherOneIsRestored() =>
        InOrder(Section(Page, "private void OpenAccount(", "private static bool SwitchTo("),
            "isOpen && Session.Client is not null", "Frame.BackStack[^1].Parameter is RustAppEntry { Kind: RustAppEntry.ProfilesKind }", "Frame.GoBack();",
            "Frame.ForwardStack.Clear();", "else Session.SwitchProfile(Frame);", "return;", "if (!SwitchTo(", "return;",
            "TryOpenSaved(Frame, choose: true)) return;", "Frame.Navigate(typeof(MainPage), MainPage.AccountChosen);", "Frame.BackStack.Clear();");

    [Fact]
    public void TheOpenAccountsSignOutLeadsToWhatOpensNext()
    {
        InOrder(Section(Page, "private async Task SignOutAccountAsync(", "private void RemoveServer("),
            "servers.ActiveAccount?.Id == id", "await Session.SignOutAccountAsync(", "if (_wasLeft) return;", "if (wasOpen)", "OpenNext();",
            "isDone = true;", "TellAccountsChanged(servers.Snapshot, isDone)");
        InOrder(Section(Page, "private void OpenNext()", "private void LeaveAccounts("), "Frame.Navigate(typeof(MainPage));", "Frame.BackStack.Clear();");
        Assert.Contains("if (Frame.CanGoBack && Session.Client is not null) Frame.GoBack();", Page);
    }

    /// <summary>The debug server's fixtures reach neither the session nor the saved list.</summary>
    [Fact]
    public void APreviewChangesOnlyItsOwnList()
    {
        InOrder(Page, "if (entry.IsPreview) servers.RemoveAccount(id, removeServer);", "Session.SignOutAccountAsync(");
        InOrder(Page, "if (entry.IsPreview) servers.Remove(id);", "else if (Session.RemoveServer(id))");
        InOrder(Section(Page, "private void SignIn(", "private async Task SignOutAccountAsync("), "entry.Preview is { }", "return;", "SwitchTo(");
        InOrder(Section(Page, "private static bool SwitchTo(", "private void SignIn("), "if (entry.IsPreview) servers.ActivateAccount(server, account);",
            "else Session.SwitchAccount(server, account);");
        InOrder(Section(Page, "private void OpenAccount(", "private static bool SwitchTo("), "if (!entry.IsPreview && isOpen", "if (entry.IsPreview)",
            "return;", "TryOpenSaved(");
        Assert.Contains("if (entry.Preview is { } preview) return preview.ProfileCounts;", Page);
    }

    private static string Read(string name) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }
}
