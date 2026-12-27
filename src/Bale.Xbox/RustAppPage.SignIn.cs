using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Xbox;

/// <summary>
/// What sign-in asks for (host.rs's <c>Request</c>): the servers on the network, a server that is saved and opened, and the
/// login that is kept. The page never sees the vault, and the login comes here once.
/// </summary>
public sealed partial class RustAppPage
{
    private LanServerDiscovery? _discovery;
    // Made when first opened.
    private SkylineModalDialog? _consent;

    private static SignInAttach? SignInOf(RustAppEntry entry) => entry.SignsIn is null ? null
        : new(DeviceIdentity.Current(), entry is { IsPreview: false, Servers.Active.Url: { } server } ? AppSettings.GetServerName(server) : null);

    private void OnSignInRequest(RustAppEntry entry, JsonElement request)
    {
        if (_wasLeft) return;
        switch (request.GetProperty("request").GetString())
        {
            case "find_servers":
                FindServers(entry, request.GetProperty("on").GetBoolean());
                break;
            case "consent":
                ShowConsent(request);
                break;
            case "use_server":
                UseServer(entry, request);
                break;
            case "forget_server":
                ForgetServer(entry, Text(request, "server")!);
                break;
            // A preview never gets this far: its page asks no server and signs nobody in.
            case "connect" when !entry.IsPreview:
                ConnectTo(entry, new Uri(Text(request, "address")!));
                break;
            case "keep_branding" when !entry.IsPreview:
                AppSettings.SetServerBranding(Text(request, "address")!, new ServerBranding(Text(request, "server_name"),
                    Uri.TryCreate(Text(request, "mark_url"), UriKind.Absolute, out var mark) ? mark : null, Text(request, "accent_color")));
                break;
            case "qr_code":
                entry.Page.TellQrCode(request.GetProperty("ticket").GetInt64(), QrCode(Text(request, "text")!));
                break;
            case "signed_in" when !entry.IsPreview:
                KeepLogin(entry, SignInLogin.Read(request));
                break;
            case "leave_app":
                LeaveUnsignedPage(entry);
                break;
        }
    }

    private void LeaveSignIn()
    {
        _discovery?.Dispose();
        _discovery = null;
        _consent?.Hide();
    }

    // ---- The server

    private void FindServers(RustAppEntry entry, bool on)
    {
        _discovery?.Dispose();
        _discovery = null;
        if (!on) return;
        _discovery = new LanServerDiscovery(Dispatcher, servers =>
        {
            if (!_wasLeft) entry.Page.TellServersFound(servers);
        });
        _discovery.Start();
    }

    /// <summary>Asks before a server without encryption is used. Cancel has the focus, and is what Back does.</summary>
    private void ShowConsent(JsonElement request)
    {
        // Host has focus again before the page hears the answer.
        void Answer(string answer)
        {
            RestoreFocus();
            _entry?.Page.Tell(answer);
        }

        if (_consent is null)
        {
            _consent = new SkylineModalDialog();
            _consent.PrimaryClicked += () => Answer("confirmed");
            _consent.Dismissed += () => Answer("dismissed");
            Root.Children.Add(_consent);
        }
        _consent.ShowModal(Text(request, "title")!, Text(request, "text"), primaryLabel: Text(request, "accept")!, secondaryLabel: Text(request, "decline"),
            initialFocus: SkylineModalDialogAction.Secondary, primaryDismisses: false, secondaryDismisses: true);
    }

    /// <summary>
    /// Saves the server and opens it. An account that is signed in to it already goes on to its profiles, unless its login is
    /// what this page is about.
    /// </summary>
    private void UseServer(RustAppEntry entry, JsonElement request)
    {
        if (entry is not { SignsIn: { } signsIn, Servers: { } servers }) return;
        try
        {
            var server = new Uri(Text(request, "address")!);
            if (request.GetProperty("allows_http").GetBoolean())
            {
                servers.ApproveHttp(server);
                Log.Info($"HTTP exact-origin consent saved preview={entry.IsPreview}");
            }
            var isNew = request.GetProperty("new") is { ValueKind: JsonValueKind.Object };
            if (isNew) Save(entry, servers, server, request.GetProperty("new"));
            var signsInAgain = signsIn.Reason == SignInReason.Expired && !isNew;
            if (!entry.IsPreview && !signsInAgain && StartPage.TryRestore(Frame, server, signsIn.Choose)) return;
            entry.Page.TellSaved(servers.Snapshot);
            entry.Page.TellServerReady(server, AppSettings.GetServerName(ServerAddress.ToBaseUrl(server)), Frame.CanGoBack);
        }
        catch (Exception error)
        {
            Log.Info($"HTTP consent or selection failed type={error.GetType().Name}");
            entry.Page.Tell("server_refused");
        }
    }

    private void Save(RustAppEntry entry, SavedServerRegistry servers, Uri server, JsonElement found)
    {
        var (name, id) = (Text(found, "name"), Text(found, "id"));
        if (entry.IsPreview)
        {
            servers.AddAndActivate(server, name, id);
            return;
        }
        Session.ActivateServer(server, name, id);
        Frame.BackStack.Clear(); // The old server's pages must never be reached any more.
    }

    /// <summary>
    /// Android 0a387afa0: the next start opens on the address, and not on the code of a server that nobody signed in to. A
    /// failed write leaves it saved, as before.
    /// </summary>
    private static void ForgetServer(RustAppEntry entry, string id)
    {
        try
        {
            entry.Servers?.Remove(id);
            Log.Info("Change server: forgot a server without an account");
        }
        catch (Exception error) { Log.Error("Change server forget", error); }
    }

    /// <summary>The client that a login on this server will be for. The page's accent is that server's from now on.</summary>
    private static void ConnectTo(RustAppEntry entry, Uri server)
    {
        if (entry.Servers is not { } servers || servers.RequiresHttpApproval(server)) return;
        if (Session.Client?.Server != server) Session.Connect(server);
        TellLook();
    }

    private static string? QrCode(string text)
    {
        try { return AboutLinks.QrSvg(text); }
        catch (Exception error)
        {
            Log.Info($"Sign-in QR failed type={error.GetType().Name}");
            return null;
        }
    }

    // ---- The login

    /// <summary>
    /// A saved account signing in again is refreshed; anyone else is saved as another account. Only for the server that is open.
    /// </summary>
    private void KeepLogin(RustAppEntry entry, SignInLogin login)
    {
        try
        {
            if (Session.Client is not { } client || client.Server != login.Server || entry.Servers is not { } servers
                || servers.Active?.Url != ServerAddress.ToBaseUrl(login.Server) || servers.RequiresHttpApproval(login.Server))
                throw new InvalidOperationException("The login is for another server.");
            client.SignIn(login.Tokens, login.ProfileId, login.ProfileToken);
            Session.AdoptSignIn(client);
            AppSettings.RenewPlaybackLogin();
            Session.Persist();
        }
        catch (Exception error)
        {
            Log.Info($"Sign-in save failed type={error.GetType().Name}");
            entry.Page.TellSignInKept(false);
            return;
        }
        Log.Info("Sign-in session saved; applying profile launch policy");
        entry.Page.TellSignInKept(true);
        Session.ContinueToHome(Frame);
    }
}
