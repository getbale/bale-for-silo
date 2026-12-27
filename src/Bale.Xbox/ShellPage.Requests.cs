using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    private CancellationTokenSource? _requestsProbe;

    /// <summary>
    /// Back in the foreground: a Rust bar that failed to open tries again. And (Android 98d077170, as the Apple apps on
    /// every foreground) re-check the requests
    /// capability, so requests an admin turned off while Bale was in the background disappear without a restart.
    /// Only while signed in with a shell; the first launch has none yet and probes when the shell opens.
    /// </summary>
    internal static void OnForeground()
    {
        if (Current is not { } shell) return;
        // A Rust bar that failed to open tries again on resume.
        shell.RetryRustBar();
        if (Session.Client is not null) _ = shell.RefreshRequestsCapabilityAsync();
    }

    /// <summary>TvMainShell.kt / RequestsFeatureStore.kt: profile-menu entry, hidden until positively enabled.</summary>
    private async Task RefreshRequestsCapabilityAsync()
    {
        // Card overlays follow the same shell-open, profile-switch and foreground refreshes.
        _ = Services.MenuCardOverlays.RefreshAsync();
        _requestsProbe?.Cancel();
        _requestsProbe?.Dispose();
        if (Session.Client is not { } client)
        {
            ShowRequestsRow(false);
            return;
        }
        var profile = client.ProfileId;
        var cancellation = new CancellationTokenSource();
        _requestsProbe = cancellation;
        ShowRequestsRow(client.Requests.Capability.Enabled);
        try
        {
            var capability = await client.Requests.RefreshCapabilityAsync(cancellation.Token);
            if (cancellation.IsCancellationRequested || Current != this || !ReferenceEquals(Session.Client, client) || client.ProfileId != profile) return;
            if (client.Requests.LastProbeError is { } error) Log.Error("Requests capability probe", error);
            else Log.Info($"Requests capability: enabled={capability.Enabled}, {client.Requests.LastProbeSummary}");
            // A model focus on a vanished row moves to the row now in its place (the model clamps it).
            ShowRequestsRow(capability.Enabled);
            // Never eject on an unresolved probe; transient errors preserve the previous answer in Core.
            if (capability.Resolved && !capability.Enabled && ContentFrame.Content is RustAppPage { ShowsOwnRequests: true } && _rootTabs.Count > 0)
            {
                Select(HomeTab);
                FocusSelectedTab();
            }
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex) { Log.Error("Requests capability", ex); }
    }

    /// <summary>
    /// RatingSourcesStore.kt: GET /api/v2/capabilities/ratings for the Sort panels. Core resets the
    /// answer on every profile or session change; a failed probe keeps the previous one.
    /// </summary>
    private static async Task RefreshRatingSourcesAsync()
    {
        if (Session.Client is not { } client) return;
        try
        {
            var shown = await client.LibraryBrowse.RatingSources.RefreshAsync();
            RustAppPage.TellLook();
            Log.Info($"Rating sources: {(shown.Count == 0 ? "none" : string.Join(",", shown.Order(StringComparer.Ordinal)))}");
        }
        catch (Exception ex) { Log.Error("Rating sources capability", ex); }
    }

    private void ShowRequestsRow(bool shown)
    {
        if (_requestsRowShown == shown) return;
        _requestsRowShown = shown;
        ProfileRowsChanged();
    }

    private void OpenRequestsFromMenu()
    {
        if (Session.Client is not { Requests.Capability.Enabled: true } client) return;
        ClosePanels();
        _personalReturnToProfile = false;
        if (ContentFrame.Content is RustAppPage { ShowsRequests: true } requests) requests.EnterAgain();
        else
        {
            // Requests is a secondary route, not another root tab: Back pops the previous root.
            ContentFrame.Navigate(typeof(RustAppPage), RustAppEntry.Requests(client));
        }
    }

#if DEBUG_SERVER
    /// <summary>POST /show/requests-sample: the Requests page with built-in rows, whatever the server's capability.</summary>
    internal bool OpenRequestsSample()
    {
        if (Session.Client is not { } client || ContentFrame.Content is RustAppPage { ShowsRequests: true }) return false;
        ClosePanels();
        _personalReturnToProfile = false;
        ContentFrame.Navigate(typeof(RustAppPage), RustAppEntry.RequestsSample(client));
        return true;
    }
#endif

    internal void FocusRequestsAvatar()
    {
        ClosePanels();
        EnterShell(-1, quiet: true, "requests return");
    }

    internal void OpenRequestDetail(RequestDetailEntry entry)
    {
        ClosePanels();
        Frame.Navigate(typeof(RequestDetailPage), entry);
    }
}
