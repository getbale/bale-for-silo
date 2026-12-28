using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>
/// What the way between the pages asks of the app's session (native/bale-app/src/navigation/host.rs's <c>Call</c>). What takes a while
/// is told when it is over (<see cref="WindowEvent"/>).
/// </summary>
internal static partial class PagesWindow
{
    private static byte[] Call(JsonElement call)
    {
        switch (Text(call, "call"))
        {
            case "open_page":
                return OpenPage();
            case "open_saved":
                return OpenSaved(new Uri(Text(call, "address")!));
            case "automatic_profile":
                return WindowAnswer.Profile(Session.AutomaticProfile);
            case "use_profile":
                Session.Client!.UseProfile(Text(call, "id"));
                return WindowAnswer.Done();
            case "open_profile":
                var chosen = call.GetProperty("profile");
                Session.OpenProfile(Text(chosen, "id")!, Text(call, "proof"), Text(chosen, "name"), HostedPage.Picture(chosen));
                return WindowAnswer.Done();
            case "close_profile":
                return WindowAnswer.Profile(Session.CloseProfile());
            case "check_closed_profile":
                _ = Session.CheckClosedProfileAsync();
                return WindowAnswer.Done();
            case "forget_closed_profile":
                Session.ForgetClosedProfile();
                return WindowAnswer.Done();
            case "reopen_profile":
                return ReopenProfile();
            case "leave_profile":
                Session.LeaveProfile();
                return WindowAnswer.Done();
            case "is_open_account":
                return WindowAnswer.Done(Saved(call)?.ActiveAccount?.Id == Text(call, "account"));
            case "switch_account":
                return SwitchAccount(call);
            case "sign_out_account":
                _ = SignOutAccountAsync(call);
                return WindowAnswer.Done();
            case "remove_server":
                return RemoveServer(call);
            case "accounts_changed":
                if (Saved(call) is { } changed) new AppPage(Page(call)).TellAccountsChanged(changed.Snapshot, Is(call, "is_done"));
                return WindowAnswer.Done();
            case "approve_http":
                return ApproveHttp(call);
            case "save_server":
                return SaveServer(call);
            case "server_ready":
                return ServerReady(call);
            case "keep_login":
                return KeepLogin(call.GetProperty("ticket").GetInt64());
            case "sign_out":
                _ = SignOutAsync(Is(call, "removes_server"));
                return WindowAnswer.Done();
            case "shell_comes":
                ShellComes();
                return WindowAnswer.Done();
            case "make_player":
                return WindowAnswer.Done(Hosted(Page(call))?.MakePlayer(call.GetProperty("play")) == true);
            case "load_play":
                _ = Hosted(Page(call))?.LoadPlayAsync(Text(call, "content_id")!, Text(call, "library"));
                return WindowAnswer.Done();
            case "ask_to_leave":
                return WindowAnswer.Done(OverlayLayer.AskToLeave());
            case "ask_to_sign_out":
                OverlayLayer.AskToSignOut();
                return WindowAnswer.Done();
            case "close_question":
                OverlayLayer.LeaveQuestion();
                return WindowAnswer.Done();
            default:
                return WindowAnswer.Failed;
        }
    }

    // ---- The open account

    /// <summary>
    /// The page that the servers and accounts on this Xbox lead to: at the app's start, and whenever the open account is another
    /// one. The first time this also reads what is saved, before anything else asks for it.
    /// </summary>
    private static byte[] OpenPage()
    {
        try
        {
            var opens = AppSession.OpenPage(DeviceIdentity.Current());
            if (opens.Read is { } read) Log.Info($"Server registry loaded servers={read.Servers} accounts={read.Accounts} pruned={read.Pruned}");
            Log.Info($"Connection route={opens.Page} launch={opens.IsStart}");
            if (opens.Page == AppOpens.Account) Session.Restore(opens);
            return WindowAnswer.Opens(opens.Page switch
            {
                AppOpens.ChangeAccount => "change_account",
                AppOpens.Address => "address",
                AppOpens.Account => "account",
                _ => "login",
            });
        }
        catch (Exception ex)
        {
            Log.Info($"Connection startup blocked type={ex.GetType().Name}");
            return WindowAnswer.Failed;
        }
    }

    /// <summary>
    /// Goes on as the open account of this server, with its saved login. Not done: it has none that still counts, or the viewer has
    /// not agreed to use the server without encryption; the login is then kept, and not sent.
    /// </summary>
    private static byte[] OpenSaved(Uri server)
    {
        try
        {
            if (AppSession.OpenSaved(server) is not { } account) return WindowAnswer.NotDone;
            Session.Restore(account);
            return WindowAnswer.Done();
        }
        catch (Exception error) { return NotSelected(error); }
    }

    private static byte[] NotSelected(Exception error)
    {
        Log.Info($"HTTP consent or selection failed type={error.GetType().Name}");
        return WindowAnswer.Failed;
    }

    private static byte[] ReopenProfile()
    {
        try { return WindowAnswer.Done(Session.ReopenProfile()); }
        catch (Exception error)
        {
            Log.Info($"Switch Profile return failed type={error.GetType().Name}");
            return WindowAnswer.Failed;
        }
    }

    /// <summary>
    /// Saves the login that waits under this ticket: a saved account signing in again is refreshed, and anyone else is saved as
    /// another account. Only for the server that is open.
    /// </summary>
    private static byte[] KeepLogin(long ticket)
    {
        try
        {
            var client = Session.Client ?? throw new InvalidOperationException("The login is for another server.");
            client.KeepSignIn(ticket);
        }
        catch (Exception error)
        {
            Log.Info($"Sign-in save failed type={error.GetType().Name}");
            return WindowAnswer.Failed;
        }
        Log.Info("Sign-in session saved; applying profile launch policy");
        return WindowAnswer.Done();
    }

    /// <summary>TvAppNavigation.kt keeps the server for Login unless the viewer explicitly removes it.</summary>
    private static async Task SignOutAsync(bool removesServer)
    {
        try { await Session.SignOutAsync(removesServer); }
        catch (Exception error) { Log.Error("Sign out", error); }
        Tell(WindowEvent.SignedOut());
    }

    // ---- The servers and accounts on this Xbox

    /// <summary>They, or the debug server's made-up ones. Null: the list can't be read.</summary>
    private static SavedServerRegistry? Saved(JsonElement call) => HostedPage.ServersOf(Is(call, "is_sample"));

    /// <summary>Makes this account the open one of its server, or none of them.</summary>
    private static byte[] SwitchAccount(JsonElement call)
    {
        try
        {
            var servers = Saved(call)!;
            var account = Text(call, "account");
            var server = Text(call, "server") ?? servers.Snapshot.Accounts.FirstOrDefault(saved => saved.Id == account)?.ServerId
                ?? throw new InvalidOperationException("The account is gone.");
            if (Is(call, "is_sample")) servers.ActivateAccount(server, account);
            else Session.SwitchAccount(server, account);
            return WindowAnswer.Done();
        }
        catch (Exception error)
        {
            Log.Info($"Account change failed type={error.GetType().Name}");
            return WindowAnswer.Failed;
        }
    }

    private static async Task SignOutAccountAsync(JsonElement call)
    {
        var wasOpen = false;
        var isDone = false;
        try
        {
            var servers = Saved(call)!;
            var (id, removesServer) = (Text(call, "account")!, Is(call, "removes_server"));
            if (Is(call, "is_sample")) servers.RemoveAccount(id, removesServer);
            else
            {
                wasOpen = servers.ActiveAccount?.Id == id;
                await Session.SignOutAccountAsync(servers.Snapshot.Accounts.First(saved => saved.Id == id), removesServer);
            }
            isDone = true;
        }
        catch (Exception error)
        {
            Log.Info($"Account sign-out failed type={error.GetType().Name}");
        }
        Tell(WindowEvent.AccountSignedOut(isDone, wasOpen));
    }

    private static byte[] RemoveServer(JsonElement call)
    {
        try
        {
            var id = Text(call, "server")!;
            if (!Is(call, "is_sample")) return WindowAnswer.Removed(Session.RemoveServer(id));
            Saved(call)!.Remove(id);
            return WindowAnswer.Removed(wasOpen: false);
        }
        catch (Exception error)
        {
            Log.Info($"Saved server removal failed type={error.GetType().Name}");
            return WindowAnswer.Failed;
        }
    }

    // ---- The server that sign-in chose

    private static byte[] ApproveHttp(JsonElement call)
    {
        try
        {
            Saved(call)!.ApproveHttp(new Uri(Text(call, "address")!));
            Log.Info($"HTTP exact-origin consent saved preview={Is(call, "is_sample")}");
            return WindowAnswer.Done();
        }
        catch (Exception error) { return NotSelected(error); }
    }

    /// <summary>Saves the server, which the app works with from now on.</summary>
    private static byte[] SaveServer(JsonElement call)
    {
        try
        {
            var address = new Uri(Text(call, "address")!);
            var found = call.GetProperty("server");
            var (name, id) = (Text(found, "name"), Text(found, "id"));
            if (Is(call, "is_sample")) Saved(call)!.AddAndActivate(address, name, id);
            else Session.ActivateServer(address, name, id);
            return WindowAnswer.Done();
        }
        catch (Exception error) { return NotSelected(error); }
    }

    private static byte[] ServerReady(JsonElement call)
    {
        try
        {
            var page = new AppPage(Page(call));
            var server = new Uri(Text(call, "address")!);
            page.TellSaved(Saved(call)!.Snapshot);
            page.TellServerReady(server, AppSettings.GetServerName(ServerAddress.ToBaseUrl(server)), Is(call, "can_go_back"));
            return WindowAnswer.Done();
        }
        catch (Exception error) { return NotSelected(error); }
    }

    // ---- The shell

    private static void ShellComes()
    {
        Log.Info("Shell: navigated to ");
        // Recovery runs after the saved login and acting profile have both been restored.
        _ = PlaybackSessions.ReplayAsync();
        // A sign-in (the shell opening for a profile) reads the connection speed; a due test follows.
        ConnectionSpeedService.Start();
        ConnectionSpeedService.Check("sign-in");
    }
}
