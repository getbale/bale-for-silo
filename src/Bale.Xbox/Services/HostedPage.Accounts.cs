using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;
using Windows.UI.Core;

namespace Bale.Xbox.Services;

/// <summary>
/// What the pages about the servers and accounts on this Xbox ask for: Settings › Accounts, Change account and sign-in. The page
/// gets the list and every change of it; it never sees the vault, and a login never comes here.
/// </summary>
internal sealed partial class HostedPage
{
    private SavedServerRegistry? _followed;
    private CancellationTokenSource? _countsRead;

#if DEBUG_SERVER
    /// <summary>The made-up servers of the debug server's previews.</summary>
    internal static ConnectionPreview Preview { get; set; } = new();

    internal SavedServerRegistry? DebugServers => _followed;
#endif

    /// <summary>The servers and accounts on this Xbox, or the made-up ones; null: they can't be read.</summary>
    internal static SavedServerRegistry? ServersOf(bool isSample)
    {
#if DEBUG_SERVER
        if (isSample) return Preview.Servers;
#endif
        try { return AppSettings.Servers; }
        catch (Exception) { return null; }
    }

    /// <summary>Until the page leaves the screen it hears of every change.</summary>
    private void FollowSaved()
    {
        if (!_parts.Contains("saved")) return;
        _followed = ServersOf(_isSample);
        if (_followed is not null) _followed.Changed += OnSavedChanged;
    }

    private void LeaveSaved()
    {
        if (_followed is not null) _followed.Changed -= OnSavedChanged;
        _followed = null;
    }

    private void OnSavedChanged() => _ = _element.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
    {
        if (_followed is { } servers) Page.TellSaved(servers.Snapshot);
    });

    private SignInAttach? SignIn() => !_parts.Contains("sign_in") ? null
        : new(DeviceIdentity.Current(), !_isSample && _followed?.Active?.Url is { } server ? AppSettings.GetServerName(server) : null);

    private void OnSavedRequest(string? what, JsonElement request, bool isOnScreen)
    {
        if (!isOnScreen) return;
        switch (what)
        {
            case "read_profile_counts" when _followed is { } servers:
                _ = ReadProfileCountsAsync(servers);
                break;
            case "forget_server":
                ForgetServer(Text(request, "server")!);
                break;
            // A sample never gets this far: its page asks no server and signs nobody in.
            case "connect" when !_isSample:
                ConnectTo(new Uri(Text(request, "address")!));
                break;
            case "keep_branding" when !_isSample:
                AppSettings.SetServerBranding(Text(request, "address")!, new ServerBranding(Text(request, "server_name"),
                    Uri.TryCreate(Text(request, "mark_url"), UriKind.Absolute, out var mark) ? mark : null, Text(request, "accent_color")));
                break;
            case "qr_code":
                Page.TellQrCode(request.GetProperty("ticket").GetInt64(), QrCode(Text(request, "text")!));
                break;
        }
    }

    /// <summary>
    /// TvChangeAccountViewModel.kt init: reads every account's profiles once, each with its own login. A server that can't be
    /// reached or refuses the login keeps the last count: nobody is signed out or asked for anything. <see cref="OnSavedChanged"/>
    /// brings the new ones to the page.
    /// </summary>
    private async Task ReadProfileCountsAsync(SavedServerRegistry servers)
    {
        using var read = new CancellationTokenSource();
        _countsRead = read;
        try
        {
            var changed = await Task.Run(() => servers.ReadProfileCounts(read.Token));
            Log.Info($"Account profile counts refreshed changed={changed}");
        }
        catch (Exception error)
        {
            Log.Info($"Account profile refresh failed type={error.GetType().Name}");
        }
        finally
        {
            if (ReferenceEquals(_countsRead, read)) _countsRead = null;
        }
    }

    /// <summary>
    /// Android 0a387afa0: the next start opens on the address, and not on the code of a server that nobody signed in to. A
    /// failed write leaves it saved, as before.
    /// </summary>
    private void ForgetServer(string id)
    {
        try
        {
            _followed?.Remove(id);
            Log.Info("Change server: forgot a server without an account");
        }
        catch (Exception error) { Log.Error("Change server forget", error); }
    }

    /// <summary>The client that a login on this server will be for. The page's accent is that server's from now on.</summary>
    private void ConnectTo(Uri server)
    {
        if (_followed is not { } servers || servers.RequiresHttpApproval(server)) return;
        if (Session.Client?.Server != server) Session.Connect(server);
        Page.TellLook(RustUi.AccentTextArgb(), ProfileAccent.Mark);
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
}
