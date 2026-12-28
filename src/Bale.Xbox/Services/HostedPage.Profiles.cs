using System.Text.Json;
using Bale.Core;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>
/// What Who's watching, a profile's form and its pictures ask for: what this Xbox remembers of who uses Bale. Settings asks for the
/// account's name as well.
/// </summary>
internal sealed partial class HostedPage
{
    private CancellationTokenSource? _accountRead;

    /// <summary>Who used Bale last, for Who's watching: a switch of the profile has already closed the one that was open.</summary>
    private LastViewer LastViewerOf(SiloClient client) => new(client.ProfileId ?? AppSettings.ProfileId ?? _closedProfile,
        client.Account?.Username ?? AppSettings.AccountName, ReadsAccount: client.Account is null, IsOfferOpen: !StoredSettings.RememberOfferAnswered);

    private void OnProfileRequest(string? what, JsonElement request)
    {
        if (_client is not { } client) return;
        switch (what)
        {
            case "profile_count":
                Session.RecordProfileCount(client, request.GetProperty("count").GetInt32());
                break;
            case "read_account":
                _ = ReadAccountAsync(client);
                break;
            case "save_setting" when Text(request, "setting") == "opens_last_profile":
                StoredSettings.OpensLastProfile = Text(request, "value") == "true";
                StoredSettings.RememberOfferAnswered = true;
                break;
            case "profile_saved":
                var saved = request.GetProperty("profile");
                Session.KeepSavedProfile(client, Text(saved, "id")!, Text(saved, "name"), Picture(saved));
                break;
            case "profile_deleted":
                Session.ForgetDeletedProfile(client, Text(request, "id")!);
                break;
        }
    }

    private async Task ReadAccountAsync(SiloClient client)
    {
        using var read = new CancellationTokenSource();
        _accountRead = read;
        try
        {
            var account = await client.GetAccountAsync(read.Token);
            if (read.IsCancellationRequested || !IsForViewer) return;
            AppSession.LearnUsername(account?.Username);
            Page.TellAccount(account?.Username);
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        // The page stays without the account's name, such as when there is no connection.
        catch (Exception error) when (error is not ApiException { ResponseStatusCode: 401 }) { Log.Error("Account name", error); }
        catch (ApiException) { }
        finally { if (ReferenceEquals(_accountRead, read)) _accountRead = null; }
    }
}
