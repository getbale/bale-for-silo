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
        var page = await OnUiAsync(PagesWindow.DebugDescribePage);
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
        switch (kind, PagesWindow.DebugPageName)
        {
            case ("requests", PagesWindow.DebugPage) when PagesWindow.DebugDrawnPage?.Kind.StartsWith("requests", StringComparison.Ordinal) == true:
                Toasts.Show("Request removed", kind: ToastKind.Done);
                break;
            case ("version", not null) when PagesWindow.Player is { } player:
                player.DebugShowVersionNotice();
                break;
            case ("buffering", not null) when PagesWindow.Player is { } player:
                player.DebugShowBufferingNotice();
                break;
            case ("card", not null):
                // A card's Play whose playback details didn't load (native/bale-app's card_play).
                Toasts.Show("Couldn't load playback details. Try again.");
                break;
            case ("card-status", PagesWindow.DebugPage):
                // Not a toast: the card menu's failed-action line (ui-pages B.2 item 4).
                OverlayLayer.Ask(Bale.Core.Native.OverlayAsk.CardStatus("Couldn't update that. Try again."));
                break;
            case ("exit", not null):
                Toasts.Show("Playback stopped because it was paused for too long.");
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
        var detail = await OnUiAsync(PagesWindow.DebugDescribePage);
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
        "rust-pages: forced failure " + (RustUi.FailsOpens ? "on" : "off") + "\n"
        + (RustUi.LastOpenFailure is { } why ? "last open failure: " + why + "\n" : string.Empty);

    private const string RustShellUsage = "usage: GET /rust-shell or POST /rust-shell?fail={on|off} or ?offline={on|off}\n";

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

    /// <summary>One text that is drawn over a page or the player, as a line of JSON; empty when it isn't.</summary>
    internal static string DrawnLine(string field, bool isDrawn, string text)
    {
        if (!isDrawn) return string.Empty;
        using var stream = new MemoryStream();
        using (var json = new System.Text.Json.Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartObject(field);
            json.WriteString("renderer", "rust");
            json.WriteString("text", text);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return "\n" + System.Text.Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>What stands over the page (native/bale-app's over_page), in the words the player's error has.</summary>
    private static string OverPageLines(string stats)
    {
        try
        {
            using var read = System.Text.Json.JsonDocument.Parse(stats);
            if (!read.RootElement.TryGetProperty("over_page", out var over) || over.ValueKind != System.Text.Json.JsonValueKind.Object) return string.Empty;
            return Line("error") + Line("notice");
            string Line(string name) => over.GetProperty(name).GetString() is { } text ? DrawnLine("error", isDrawn: true, text) : string.Empty;
        }
        catch (System.Text.Json.JsonException)
        {
            return string.Empty;
        }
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
        var overlays = await OnFfmpegUiAsync(() => OverlayLayer.DebugLines()
            + (PagesWindow.Player is { } player ? player.DebugRustError + player.DebugRustStatsPane
                : PagesWindow.DebugDrawnPage is not null ? OverPageLines(stats) : string.Empty));
        return ("200 OK", stats + overlays + "\nApp memory: " + memory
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
        if (PagesWindow.IsFading) return ("409 Conflict", "a page is still opening\n");
        if (OpenPopups().Count > 0) return ("409 Conflict", "dismiss the open overlay first\n");
        if (!open)
        {
            if (PagesWindow.InPlayersPlace is not RustHomePage) return ("409 Conflict", "rust-home is not open\n");
            PagesWindow.DebugCloseRustHome();
        }
        else if (PagesWindow.InPlayersPlace is RustHomePage) return ("409 Conflict", "rust-home is already open\n");
        else if (PagesWindow.Player is not null) return ("409 Conflict", "leave the player first\n");
        else PagesWindow.DebugOpenRustHome();

        while (PagesWindow.IsFading || PagesWindow.InPlayersPlace is RustHomePage { IsLoaded: false })
            await Task.Delay(50, cancellation);
        if (!open) return null;
        if (PagesWindow.InPlayersPlace is not RustHomePage page) return ("409 Conflict", "navigation was superseded\n");
        return page.DebugIsOpen ? null : ("500 Internal Server Error", "bale_ui opened no page (see /log)\n");
    }
}
#endif
