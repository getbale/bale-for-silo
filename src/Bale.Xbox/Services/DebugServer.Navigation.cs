#if DEBUG_SERVER
using Bale.Core.Native;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    private static readonly SemaphoreSlim NavigationGate = new(1, 1);

    /// <summary>A focus decision worth tracing (navlog kind "focus"): where a page put focus on its return, and why.</summary>
    internal static void RecordFocus(string detail)
    {
        DebugNavigationHistory.Shared.Add("focus", detail);
        Log.Info("Focus: " + detail);
    }

    private static string NavigationFocus() => PagesWindow.DebugFocusElement is { } drawn ? drawn
        : FocusManager.GetFocusedElement() is FrameworkElement element
        ? DebugNavigationHistory.Identity(element.GetType().Name) + "#" + DebugNavigationHistory.Identity(element.Name)
        : "none";

    private static async Task RecordCommandAsync(string path, IReadOnlyDictionary<string, string> query, string status)
    {
        var command = path switch
        {
            "/type" => $"type characters={query.GetValueOrDefault("text")?.Length ?? 0}",
            "/goto" => $"goto characters={query.GetValueOrDefault("target")?.Length ?? 0}",
            "/open" or "/play" => path.TrimStart('/') + " content=" + DebugNavigationHistory.Identity(query.GetValueOrDefault("id")),
            "/play-url" => "play-url [redacted-url]",
            "/home" => "home",
            _ when path.StartsWith("/key/", StringComparison.Ordinal) => "key " + DebugNavigationHistory.Identity(path[5..]),
            _ when path.StartsWith("/press/", StringComparison.Ordinal) => "press " + DebugNavigationHistory.Identity(path[7..]),
            _ => null,
        };
        if (command is null) return;
        var focus = await OnFfmpegUiAsync(NavigationFocus);
        DebugNavigationHistory.Shared.Add("command", $"{command} HTTP={status.Split(' ')[0]} focus={focus}");
    }

    private static async Task<(string Status, string Body)> NavigateDebugAsync(DebugNavigationRequest? request, bool play = false)
    {
        if (!NavigationGate.Wait(0)) return ("409 Conflict", "another debug navigation is in progress\n");
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(play ? 90 : 30));
        try
        {
            var operation = await OnFfmpegUiAsync(() => NavigateOnUiAsync(request, play, deadline.Token));
            return await operation;
        }
        catch (OperationCanceledException) when (deadline.IsCancellationRequested)
        {
            return ("408 Request Timeout", "debug navigation timed out\n" + await OnFfmpegUiAsync(NavigationSummary));
        }
        catch (Exception ex)
        {
            return ("500 Internal Server Error", $"debug navigation failed hr=0x{unchecked((uint)ex.HResult):X8}\n");
        }
        finally { NavigationGate.Release(); }
    }

    private static async Task<(string Status, string Body)> NavigateDebugUrlAsync(DebugPlayUrlRequest request)
    {
        if (!NavigationGate.Wait(0)) return ("409 Conflict", "another debug navigation is in progress\n");
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(90));
        try
        {
            return await await OnFfmpegUiAsync(() => NavigateUrlOnUiAsync(request, deadline.Token));
        }
        catch (OperationCanceledException) when (deadline.IsCancellationRequested)
        {
            return ("408 Request Timeout", "debug file navigation timed out\n" + await OnFfmpegUiAsync(NavigationSummary));
        }
        catch (Exception ex)
        {
            return ("500 Internal Server Error", $"debug file navigation failed hr=0x{unchecked((uint)ex.HResult):X8}\n");
        }
        finally { NavigationGate.Release(); }
    }

    private static async Task<(string Status, string Body)> NavigateUrlOnUiAsync(DebugPlayUrlRequest request, CancellationToken cancellation)
    {
        if (Session.Client is not { IsSignedIn: true, ProfileId: { Length: > 0 } profile } client)
            return ("409 Conflict", "no profile selected\n");
        bool SameProfile() => ReferenceEquals(Session.Client, client) && client.ProfileId == profile;
        if (PagesWindow.Player is { } previous)
        {
            await previous.DebugStopForNavigationAsync().WaitAsync(cancellation);
            if (!SameProfile() || !ReferenceEquals(PagesWindow.Player, previous))
                return ("409 Conflict", "navigation or profile changed while stopping the player\n");
        }
        cancellation.ThrowIfCancellationRequested();
        if (OpenPopups().Count > 0) return ("409 Conflict", "dismiss the open overlay before playback\n");
        var handoff = new PlayerRequest(request.Detail(), new(DebugPlayUrlRequest.FileId), request.StartSeconds, true) { DebugUrl = request };
        // Back returns to the page below, never to a stopped player that starts itself again.
        PagesWindow.DebugOpenPlayer(handoff);
        if (PagesWindow.Player is not { } player) return ("500 Internal Server Error", "Player navigation failed\n");
        while (SameProfile() && ReferenceEquals(PagesWindow.Player, player))
        {
            cancellation.ThrowIfCancellationRequested();
            if (player.DebugNavigationFailed)
            {
                var failure = player.DebugNavigationFailure;
                return (failure.Status, failure.Body + NavigationSummary());
            }
            if (player.IsLoaded && player.DebugNavigationReady && !PagesWindow.IsFading)
                return ("200 OK", NavigationSummary());
            await Task.Delay(50, cancellation);
        }
        return ("409 Conflict", "player navigation was superseded\n");
    }

    private static string NavigationSummary()
    {
        var summary = "Page: " + DescribePage() + "\n";
        if (PagesWindow.Player is { } player)
            return summary + "Player: " + player.DebugPlayback + "\n" + player.DebugPlanDelivery;
        return summary + "Focus: " + DescribeFocus() + "\n";
    }

    private static async Task<(string Status, string Body)> NavigateOnUiAsync(DebugNavigationRequest? request, bool play, CancellationToken cancellation)
    {
        // Never choose a profile or use a saved profile on behalf of the test.
        if (Session.Client is not { IsSignedIn: true, ProfileId: { Length: > 0 } profile } client)
            return ("409 Conflict", "no profile selected\n");

        bool SameProfile() => ReferenceEquals(Session.Client, client) && client.ProfileId == profile;
        if (PagesWindow.Player is { } previous)
        {
            await previous.DebugStopForNavigationAsync().WaitAsync(cancellation);
            cancellation.ThrowIfCancellationRequested();
            if (!SameProfile() || !ReferenceEquals(PagesWindow.Player, previous))
                return ("409 Conflict", "navigation or profile changed while stopping the player\n");
        }
        if (!SameProfile()) return ("409 Conflict", "profile changed during navigation\n");
        cancellation.ThrowIfCancellationRequested();

        if (request is null)
        {
            // A new shell: an old Home, still there from before, must not satisfy the command.
            PagesWindow.Tell(WindowEvent.DebugHome());
            if (!PagesWindow.DebugHasShell) return ("500 Internal Server Error", "Home navigation failed\n");
            while (SameProfile() && PagesWindow.DebugHasShell)
            {
                cancellation.ThrowIfCancellationRequested();
                if (PagesWindow.DebugHomeReady && !PagesWindow.IsFading)
                    return ("200 OK", NavigationSummary() + "Back stack: empty\n");
                await Task.Delay(50, cancellation);
            }
            return ("409 Conflict", "Home navigation was superseded\n");
        }

        // As the pages open it: episodes and seasons open their series in place. A player that was stopped is no way back.
        if (PagesWindow.DebugOpenTitle(request.ContentId) is not { } detail)
            return ("500 Internal Server Error", "Detail navigation failed\n");
        var title = PagesWindow.DebugTitle(detail, client);
        while (SameProfile() && ReferenceEquals(PagesWindow.DebugDrawnPage, detail))
        {
            cancellation.ThrowIfCancellationRequested();
            var state = title.State.State;
            if (state == "not-found") return ("404 Not Found", "unknown content id\n");
            if (state == "failed") return ("500 Internal Server Error", "Detail load failed\n");
            if (state == "loaded" && !PagesWindow.IsFading)
            {
                var selection = await title.SelectPlaybackAsync(request, cancellation);
                cancellation.ThrowIfCancellationRequested();
                if (!SameProfile() || !ReferenceEquals(PagesWindow.DebugDrawnPage, detail))
                    return ("409 Conflict", "navigation or profile changed during file selection\n");
                if (selection.Status != "200 OK") return selection;
                if (!play) return ("200 OK", NavigationSummary() + "Status: loaded\n" + title.Selection);
                if (OpenPopups().Count > 0) return ("409 Conflict", "dismiss the open overlay before playback\n");
                cancellation.ThrowIfCancellationRequested();
                await title.OpenPlayerAsync(request, cancellation);
                if (!SameProfile()) return ("409 Conflict", "profile changed during playback handoff\n");
                if (PagesWindow.Player is not { } player) return ("409 Conflict", "Detail Play handoff failed; no player opened\n");
                while (SameProfile() && ReferenceEquals(PagesWindow.Player, player))
                {
                    cancellation.ThrowIfCancellationRequested();
                    if (player.DebugNavigationFailed)
                    {
                        var failure = player.DebugNavigationFailure;
                        return (failure.Status, failure.Body + NavigationSummary());
                    }
                    if (player.IsLoaded && player.DebugNavigationReady && !PagesWindow.IsFading)
                        return ("200 OK", NavigationSummary());
                    await Task.Delay(50, cancellation);
                }
                return ("409 Conflict", "player navigation was superseded\n");
            }
            await Task.Delay(50, cancellation);
        }
        return ("409 Conflict", "Detail navigation was superseded\n");
    }
}
#endif
