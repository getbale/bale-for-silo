#if DEBUG_SERVER
using System.Globalization;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    private const string RustHomeUsage = "usage: GET /rust-home or POST /rust-home?action={open|close}\n";

    private const string RustGridUsage = "usage: GET /rust-grid\n";

    private static async Task<(string Status, string Body)> RustGridStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var page = await OnUiAsync(RustUi.DescribeApp);
        return (status, "rust-grid: every grid page is RustAppPage (no switch)\n" + (page.Length == 0 ? page : page + "\n") + body);
    }

    private const string RustLandingUsage = "usage: GET /rust-landing\n";

    private const string RustDetailUsage = "usage: GET /rust-detail\n";

    private const string RustSearchUsage = "usage: GET /rust-search\n";

    private const string RustSettingsUsage = "usage: GET /rust-settings\n";

    private const string RustProfileEditorUsage = "usage: GET /rust-profile-editor\n";

    private static async Task<(string Status, string Body)> RustProfileEditorStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return (status, "rust-profile-editor: New/Edit profile and Choose a picture are drawn by native/bale-ui (no switch)\n" + failure + body);
    }

    /// <summary>`toast {requests|exit|version|buffering|card|sample}`: each caller's toast where it shows on its own.</summary>
    private static string PreviewToast(string kind)
    {
        switch (kind, CurrentPage(out _))
        {
            case ("requests", RustAppPage { ShowsRequests: true }):
                Toasts.Show("Request removed", kind: ToastKind.Done);
                break;
            case ("version", PlayerPage player):
                player.DebugShowVersionNotice();
                break;
            case ("buffering", PlayerPage player):
                player.DebugShowBufferingNotice();
                break;
            case ("card", not null):
                // A card's Play whose playback details didn't load (CardPlayback).
                Toasts.Show(CardPlayback.LoadFailed);
                break;
            case ("card-status", { } page) when Descendants(page).OfType<Controls.CardActionMenu>().FirstOrDefault() is { } menu:
                // Not a toast: the card menu's failed-action line (ui-pages B.2 item 4).
                menu.ShowStatus("Couldn't update that. Try again.");
                break;
            case ("exit", not null):
                Toasts.Show(Bale.Core.Playback.PlaybackServerEnds.Notice(Bale.Core.Playback.PlaybackServerEnd.PausedTimeout));
                break;
            case ("sample", not null):
                Toasts.Show("Request sent", "You'll be told when it's ready to watch", ToastKind.Done);
                break;
            default:
                return "open the page that shows this toast\n";
        }
        return "toast triggered\n";
    }

    private const string RustPlayerUsage = "usage: GET /rust-player or POST /rust-player?mode={fail-on|fail-off}\n";

    private static async Task<(string Status, string Body)> RustPlayerStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return (status, "rust-player: " + (PlayerPage.ForcePlayerFailure ? "fail-on" : "fail-off") + "\n" + failure + body);
    }

    private const string RustCalendarUsage = "usage: GET /rust-calendar\n";

    private static async Task<(string Status, string Body)> RustCalendarStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return (status, "rust-calendar: the Calendar and its month picker are drawn by native/bale-ui (no switch)\n" + failure + body);
    }

    private const string RustRequestsUsage = "usage: GET /rust-requests\n";

    private static async Task<(string Status, string Body)> RustRequestsStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        // The page of a requested title: its state, action row, focus and what is in flight.
        var detail = await OnUiAsync(RustUi.DescribeApp);
        detail = detail.StartsWith("Request detail:", StringComparison.Ordinal) ? detail + "\n" : string.Empty;
        return (status, "rust-requests: Requests and Request detail are drawn by native/bale-ui (no switch)\n" + failure + detail + body);
    }

    private const string RustDialogsUsage = "usage: GET /rust-dialogs or POST /rust-dialogs?fail={on|off}\n";

    private static async Task<(string Status, string Body)> RustDialogsStatsAsync() => ("200 OK", await OnUiAsync(RustDialogsStats));

    private static string RustDialogsStats()
    {
        if (OverlayLayer.DebugDescribe() is not { } shown) return "rust-dialogs: the layer over the pages isn't there\n";
        var failure = shown.GetProperty("last_dialog_failure").GetString() is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return "rust-dialogs: drawn by native/bale-ui (no switch); forced failure " + (shown.GetProperty("dialogs_fail").GetBoolean() ? "on" : "off")
            + "\n" + failure + shown.GetProperty("dialog").GetRawText() + "\n";
    }

    private const string RustPagesUsage = "usage: GET /rust-pages or POST /rust-pages?fail={on|off}\n";

    private static string RustPagesStats() =>
        "rust-pages: forced failure " + (Bale.Xbox.Controls.RustPageFailure.FailOpens ? "on" : "off") + "\n"
        + (RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty);

    private const string RustShellUsage = "usage: GET /rust-shell or POST /rust-shell?fail={on|off}\n";

    /// <summary>Runs on the UI thread: the focus line reads the model's XAML row.</summary>
    private static string RustShellStats()
    {
        // Each line on its own: one failing reader prints its error instead of failing the whole request.
        static string Line(Func<string> read)
        {
            try { return read(); }
            catch (Exception ex) { return $"error {ex.GetType().Name}: {ex.Message}"; }
        }
        var failure = RustBar.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return "rust-shell: " + (ShellPage.RustBarDown ? "down (the Rust bar failed to open; the next page or app resume tries again)" : "rust")
            + (RustBar.FailOpens ? " (forced failure on)" : string.Empty) + "\n" + failure
            + "bar open: " + Line(() => RustBar.Current is { IsOpen: true } bar
                ? $"yes\nbar size: {bar.Size.Width:0.#}x{bar.Size.Height:0.#} epx at scale {bar.Size.Scale:0.##}\ntabs: {bar.Tabs}"
                : "no") + "\n"
            + "menu open: " + Line(() => RustMenu.Current is { IsOpen: true } menu && ShellPage.Current?.ProfileMenuVisible == true
                ? $"yes\nmenu size: {menu.Size.Width:0.#}x{menu.Size.Height:0.#} epx at scale {menu.Size.Scale:0.##}\nmenu rows: {menu.Rows}" : "no") + "\n"
            + "cascade: " + Line(() => RustPieces.Current is { IsOpen: true, Menu: not "none" } pieces ? $"{pieces.Menu} (drawn from the model)\ncascade rows: {pieces.Rows}" : "none") + "\n"
            + "keys: " + Line(() => ShellPage.Current?.RustShellFocusText() ?? "none (no bar)") + "\n"
            + "drawing: " + Line(() => RustBar.Current is { IsOpen: true } ? RustBar.ShellMemory() : "bar closed") + "\n";
    }

    private const string RustHomeSectionsUsage = "usage: GET /rust-home-sections\n";

    private static async Task<(string Status, string Body)> RustHomeSectionsStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return (status, "rust-home-sections: Customize Home is drawn by native/bale-ui (no switch)\n" + failure + body);
    }

    private const string RustSignInUsage = "usage: GET /rust-signin\n";

    private static async Task<(string Status, string Body)> RustSignInStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return (status, "rust-signin: the sign-in pages are drawn by native/bale-ui (no switch)\n" + failure + body);
    }

    private const string RustProfilesUsage = "usage: GET /rust-profiles\n";

    private static async Task<(string Status, string Body)> RustProfilesStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        return (status, "rust-profiles: Who's watching and Manage profiles are drawn by native/bale-ui (no switch)\n" + body);
    }

    private static async Task<(string Status, string Body)> RustSettingsStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        var failure = RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty;
        return (status, "rust-settings: Settings, Accounts and Change account are drawn by native/bale-ui (no switch)\n" + failure + body);
    }

    private static async Task<(string Status, string Body)> RustSearchStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        return (status, "rust-search: the top bar's Search is a page of native/bale-app\n" + body);
    }

    private static async Task<(string Status, string Body)> RustDetailStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        return (status, "rust-detail: every title's Detail is a page of native/bale-app (RustAppPage)\n" + body);
    }

    private static async Task<(string Status, string Body)> RustLandingStatsAsync()
    {
        var (status, body) = await RustHomeStatsAsync();
        return (status, "rust-landing: Home, Recommended and For You are RustAppPage (the only landing page)\n" + body);
    }

    /// <summary>The open Rust landing or grid page as Trueline screen JSON (Trueline's README, "A screen").</summary>
    private static async Task<(string Status, string Body)> RustTruelineAsync()
    {
        var (json, reason) = await OnFfmpegUiAsync(() =>
        {
            try { return RustUi.Trueline(); }
            catch (Exception ex) { return (null, $"unavailable ({ex.GetType().Name})"); }
        });
        return json is null ? ("409 Conflict", reason + "\n") : ("200 OK", json + "\n");
    }

    private static async Task<(string Status, string Body)> RustHomeStatsAsync()
    {
        var stats = await OnFfmpegUiAsync(() =>
        {
            try { return RustUi.Stats(); }
            catch (Exception ex) { return $"unavailable ({ex.GetType().Name})"; }
        });
        string memory;
        try { memory = (MemoryManager.AppMemoryUsage / (1024.0 * 1024.0)).ToString("0.0", CultureInfo.InvariantCulture) + " MiB"; }
        catch (Exception) { memory = "unavailable"; }
        var panelLine = await OnUiAsync(() =>
        {
            var failure = RustPanel.LastOpenFailure is { } why ? "\nPanel last open failure: " + why : string.Empty;
            var open = RustPanel.Current is { IsOpen: true } ? "\nPanel: " + RustPanel.Stats() : string.Empty;
            return failure + open;
        });
        var overlays = await OnFfmpegUiAsync(() => OverlayLayer.DebugLines()
            + Controls.CardActionMenu.ActiveStatus?.DebugRustStatus + (CurrentPage(out _) switch
        {
            PlayerPage player => player.DebugRustError + player.DebugRustStatsPane,
            RustAppPage app => app.DebugRustError,
            _ => string.Empty,
        }));
        return ("200 OK", stats + panelLine + overlays + "\nApp memory: " + memory
            + "\nHandles: " + (DebugProcessCpu.HandleCount()?.ToString(CultureInfo.InvariantCulture) ?? "unavailable") + "\n");
    }

    /// <summary>Opens RustHomePage over the page shown, or goes back from it; returns once the fade has ended.</summary>
    private static async Task<(string Status, string Body)> RustHomeAsync(bool open)
    {
        if (!NavigationGate.Wait(0)) return ("409 Conflict", "another debug navigation is in progress\n");
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(15));
        try
        {
            var refused = await await OnFfmpegUiAsync(() => RustHomeOnUiAsync(open, deadline.Token));
            return refused ?? await RustHomeStatsAsync();
        }
        catch (OperationCanceledException) when (deadline.IsCancellationRequested)
        {
            return ("408 Request Timeout", "rust-home timed out\n");
        }
        catch (Exception ex)
        {
            return ("500 Internal Server Error", $"rust-home failed hr=0x{unchecked((uint)ex.HResult):X8}\n");
        }
        finally { NavigationGate.Release(); }
    }

    private static async Task<(string Status, string Body)?> RustHomeOnUiAsync(bool open, CancellationToken cancellation)
    {
        if (Window.Current.Content is not Frame frame) return ("409 Conflict", "no navigation frame\n");
        if (PageFrame.IsTransitioning) return ("409 Conflict", "a page is still opening\n");
        if (OpenPopups().Count > 0) return ("409 Conflict", "dismiss the open overlay first\n");
        if (!open)
        {
            if (frame.Content is not RustHomePage || !frame.CanGoBack) return ("409 Conflict", "rust-home is not open\n");
            frame.GoBack();
        }
        else if (frame.Content is RustHomePage) return ("409 Conflict", "rust-home is already open\n");
        else if (frame.Content is PlayerPage) return ("409 Conflict", "leave the player first\n");
        else if (!frame.Navigate(typeof(RustHomePage))) return ("500 Internal Server Error", "navigation failed\n");

        while (PageFrame.IsTransitioning || frame.Content is RustHomePage { IsLoaded: false })
            await Task.Delay(50, cancellation);
        if (!open) return null;
        if (frame.Content is not RustHomePage page) return ("409 Conflict", "navigation was superseded\n");
        return page.DebugIsOpen ? null : ("500 Internal Server Error", "bale_ui opened no page (see /log)\n");
    }

    /// <summary>Every element under <paramref name="root"/> in the visual tree, depth first.</summary>
    internal static IEnumerable<FrameworkElement> Descendants(DependencyObject root)
    {
        for (var i = 0; i < Windows.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = Windows.UI.Xaml.Media.VisualTreeHelper.GetChild(root, i);
            if (child is FrameworkElement element) yield return element;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
    }
}
#endif
