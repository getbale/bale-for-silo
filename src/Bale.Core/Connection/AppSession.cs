using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>Something that a page or the shell has to look at again (app_session.rs's <c>News</c>).</summary>
public enum AppNews { List = 1, Reachability = 2, ServerVersion = 3, Network = 4 }

/// <summary>How many servers and accounts were read at the start, for the log.</summary>
/// <param name="Pruned">Servers without an account that went.</param>
public sealed record ReadList(int Servers, int Accounts, int Pruned);

/// <summary>The page that the saved servers and accounts lead to.</summary>
public enum AppOpens
{
    /// <summary>The viewer chooses an account.</summary>
    ChangeAccount,
    /// <summary>There is no server: its address is asked for.</summary>
    Address,
    /// <summary>Nobody is signed in on the server.</summary>
    Login,
    /// <summary>Somebody is. <see cref="SiloClient.BecomeOpen"/> signs the next client in with the saved login.</summary>
    Account,
}

/// <param name="IsStart">The app has just started.</param>
/// <param name="Read">Null when what is saved was read before.</param>
/// <param name="Server">Of the account that opens.</param>
/// <param name="ProfileName">Of the profile that opens without a question; null when Who's watching asks.</param>
/// <param name="ProfilePicture">Its picture's address.</param>
public sealed record AppOpening(AppOpens Page, bool IsStart, ReadList? Read, Uri? Server, string? ProfileName, Uri? ProfilePicture);

/// <summary>What is left to do after somebody left.</summary>
/// <param name="Accounts">How many accounts are gone.</param>
/// <param name="WasActive">The app worked with the server that is gone.</param>
/// <param name="EndsClient">The open client was one of them: it ends its session on the server, and is closed.</param>
/// <param name="Ticket">For <see cref="AppSession.Revoke"/>.</param>
public sealed record LeftSession(int Accounts, bool WasActive, bool EndsClient, long Ticket);

/// <summary>
/// The app's session, which Rust keeps (native/bale-core/src/app_session.rs): the saved servers and accounts, whoever is signed
/// in, and what of it is stored when. Here is what the host asks of it; the pages and the way between them are the host's.
/// </summary>
public static class AppSession
{
    // UI thread only.
    private static bool _listens;

    /// <summary>On any thread. A handler only passes it on.</summary>
    public static event Action<AppNews>? Heard;

    public static SavedServerRegistry Servers => SavedServerRegistry.OfApp;

    /// <summary>The server doesn't answer.</summary>
    public static bool IsServerUnreachable => BaleCoreConnection.KnownSession()?.IsUnreachable == true;

    /// <summary>What the server says it runs, for logs and the debug server only.</summary>
    public static string? ServerVersion => BaleCoreConnection.KnownSession()?.ServerVersion;

    /// <summary>Only on screen the app looks whether its server is there.</summary>
    public static void SetOnScreen(bool isOnScreen) => BaleCoreConnection.Ask("app.set_on_screen", isOnScreen);

    /// <summary>Looks at once. <see cref="AppNews.Reachability"/> tells what came of it.</summary>
    public static void Retry() => BaleCoreConnection.Ask("app.retry");

    /// <summary>
    /// The page to open now, at the app's start or because the open account is another one. The first time it reads what is
    /// saved, on the first start with accounts from what older versions kept. A list that can't be read throws, and is left as
    /// it is.
    /// </summary>
    /// <param name="device">What every request says of this app and this Xbox.</param>
    public static unsafe AppOpening OpenPage(ClientIdentity device)
    {
        var opens = BaleCoreConnection.OpenPage(SiloRequestHeaders.All(device));
        if (!_listens && bale_core_app_listen(&OnNews) != 0) throw new BaleCoreException("The app has no session.");
        _listens = true;
        return opens;
    }

    /// <summary>
    /// Goes on as the open account of this server. Null: it has no login that still counts, or the viewer has not agreed to use
    /// the server without encryption; the login is then kept, and not sent.
    /// </summary>
    public static AppOpening? OpenSaved(Uri server) => BaleCoreConnection.OpenSaved(ServerAddress.ToBaseUrl(server));

    /// <summary>Saves the login and the profile of the open client for its account.</summary>
    /// <param name="name">The profile's, as it is shown.</param>
    public static void Persist(string? name, Uri? picture) =>
        BaleCoreConnection.Ask("app.persist", json => BaleCoreConnection.WriteShown(json, name, picture));

    /// <summary>
    /// Saves this server when it is new, and works with it from now on. The client of the one before is to be closed.
    /// </summary>
    /// <param name="shownName">Of the profile that is open there.</param>
    /// <returns>Whether an account is open on it.</returns>
    public static bool ActivateServer(Uri server, string? name, string? verifiedId, string? shownName, Uri? shownPicture) =>
        BaleCoreConnection.ActivateServer(server.ToString(), name, verifiedId, shownName, shownPicture);

    /// <summary>Opens another account, or with null nobody, so that somebody new signs in. The client is to be closed.</summary>
    public static void SwitchAccount(string serverId, string? accountId, string? shownName, Uri? shownPicture) =>
        BaleCoreConnection.Ask("app.switch_account", json =>
        {
            json.WriteString("server_id", serverId);
            json.WriteString("account_id", accountId);
            json.WriteStartObject("shown");
            BaleCoreConnection.WriteShown(json, shownName, shownPicture);
            json.WriteEndObject();
        });

    /// <summary>Nobody acts any more, and nobody is remembered to: Who's watching asks again.</summary>
    public static void ClearProfile() => BaleCoreConnection.Ask("app.clear_profile");

    /// <summary>The open account doesn't remember this profile any more.</summary>
    public static void ForgetProfile(string profile) => BaleCoreConnection.Ask("app.forget_profile", profile);

    /// <summary>What the server calls the open account; nothing changes without a name.</summary>
    public static void LearnUsername(string? name) => BaleCoreConnection.Ask("app.learn_username", name);

    /// <summary>Signs out of every account on this server and forgets it.</summary>
    public static LeftSession RemoveServer(string id) => BaleCoreConnection.Leave("app.remove_server", id);

    /// <summary>Signs out of an account that isn't open.</summary>
    /// <param name="removesServer">Its server goes with it.</param>
    public static LeftSession SignOutAccount(string id, bool removesServer) => BaleCoreConnection.Leave("app.sign_out_account", id, removesServer);

    /// <summary>Signs out of the open account. Its client then ends the session on the server.</summary>
    public static LeftSession SignOut(bool removesServer) => BaleCoreConnection.Leave("app.sign_out", string.Empty, removesServer);

    /// <summary>Ends the sessions of the accounts that are gone, and waits for their servers: not for the UI thread.</summary>
    /// <returns>How many servers didn't hear it.</returns>
    public static int Revoke(LeftSession left) => BaleCoreConnection.Revoke(left.Ticket);

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static void OnNews(int news)
    {
        try
        {
            if (news == (int)AppNews.List) SavedServerRegistry.OfApp.TellChanged();
            Heard?.Invoke((AppNews)news);
        }
        catch { /* Nothing may unwind into Rust. */ }
    }

    [DllImport("bale_native", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_app_listen(delegate* unmanaged[Cdecl]<int, void> hear);
}
