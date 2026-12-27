using Bale.Core.Layout;
using Bale.Core.Profiles;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// ui-components.md B.4, Profile menu: the header (the acting profile's name, server and avatar) and its rows as data,
/// drawn by native/bale-ui (ShellPage.RustMenu.cs) and keyed by the shell model. Rows: History, Requests (once the server
/// enables it), Settings, Switch profile or Add profile (ProfileMenuRow.kt), Change account, Sign out.
/// </summary>
public sealed partial class ShellPage
{
    private bool _signingOut;
    private string _profileName = string.Empty;
    private string _profileServer = string.Empty;
    private string _profileInitial = string.Empty;
    private bool _requestsRowShown;
    private ProfileMenuRow _profileMenuRow = ProfileMenuRow.SwitchProfile;

    /// <summary>A menu row: its label (also Narrator's name), Lucide icon, whether it is destructive, and what it does.</summary>
    private sealed record ShellMenuRow(string Label, string Icon, bool Destructive, Action Choose);

    private void InitializeProfileMenu()
    {
        var tokens = LayoutV2.Tokens;
        // Where the menu hangs: under the bar, its right edge on the content's (as the avatar's).
        RustMenuHost.Width = tokens.MenuPanelWidth;
        RustMenuHost.Margin = new Thickness(0, tokens.TopBarBottom + tokens.GapSmall, tokens.Platform.Width - tokens.ContentRight, 0);
        SignOutPrompt.SignOutRequested += OnSignOutRequested;
        SignOutPrompt.Dismissed += OnSignOutDismissed;
    }

    private static double ProfileIconGap => 6 * LayoutV2.Tokens.Unit;

    /// <summary>The profile menu's visible rows, in order.</summary>
    private ShellMenuRow[] ProfileRows()
    {
        var rows = new List<ShellMenuRow>(6) { new("History", "history", false, () => OpenPersonalList("history")) };
        if (_requestsRowShown) rows.Add(new("Requests", "inbox", false, OpenRequestsFromMenu));
        rows.Add(new("Settings", "settings", false, OpenSettings));
        if (_profileMenuRow == ProfileMenuRow.SwitchProfile) rows.Add(new("Switch profile", "users", false, OpenSwitchProfile));
        else if (_profileMenuRow == ProfileMenuRow.AddProfile) rows.Add(new("Add profile", "user-plus", false, OpenAddProfile));
        rows.Add(new("Change account", "arrow-left-right", false, OpenChangeAccount));
        rows.Add(new("Sign out", "log-out", true, OpenSignOut));
        return [.. rows];
    }

    /// <summary>The rows changed (Requests shown or hidden, the profile row): the open menu and the model follow.</summary>
    private void ProfileRowsChanged()
    {
        if (!_profileMenuOpen) return;
        SyncShellRows();
        SyncRustMenu();
    }

    private void OpenProfilePanel()
    {
        Log.Info("Profile menu open");
        ClosePanels();
        _profileMenuOpen = true;
        UpdateTopBarFocus();
        _ = RefreshRequestsCapabilityAsync();
    }

    private void DismissProfileMenu()
    {
        ClosePanels();
        EnterShell(-1, quiet: true, "profile dismiss");
    }

    /// <summary>ProfileMenuRow.kt: Switch Profile, Add Profile or no row, by the account's profile count and limit.</summary>
    private void ShowProfileRow(ProfileMenuRow row)
    {
        if (_profileMenuRow == row) return;
        _profileMenuRow = row;
        ProfileRowsChanged();
    }

    private void OpenSwitchProfile()
    {
        ClosePanels();
        SwitchProfile();
    }

    private void OpenAddProfile()
    {
        if (_signingOut) return;
        // TvMainShell.kt closes the menu, then opens the picker's new-profile form (primary PIN first).
        ClosePanels();
        SwitchProfile(add: true);
    }

    private void OpenSignOut()
    {
        if (_signingOut) return;
        // TvMainShell.kt hides the profile dropdown before opening the dialog.
        ClosePanels();
        SignOutPrompt.Show();
    }

    private async void OnSignOutRequested(bool removeServer) => await SignOutAsync(removeServer);

    private void OnSignOutDismissed()
    {
        // TvMainShell.kt's dismissProfileMenu restores the avatar, not the old Sign Out row.
        if (Current == this && !_signingOut) DismissProfileMenu();
    }

    private void OpenChangeAccount()
    {
        if (_signingOut) return;
        // TvAppNavigation.kt pushes Change Account over the shell without destroying the signed-in session.
        ClosePanels();
        _personalReturnToProfile = true;
        Frame.Navigate(typeof(RustAppPage), RustAppEntry.ChangeAccount());
    }
}
