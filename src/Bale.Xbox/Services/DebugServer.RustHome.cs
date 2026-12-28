#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    private const string RustHomeUsage = "usage: GET /rust-home or POST /rust-home?action={open|close}\n";

    [DllImport("bale_native", ExactSpelling = true)] private static extern unsafe int bale_debug_server_measure(byte** text, nuint* length);
    [DllImport("bale_native", ExactSpelling = true)] private static extern unsafe void bale_ui_free(byte* text, nuint length);

    /// <summary>What Rust measures of what it draws, as the `rust-` readings have it.</summary>
    private static async Task<(string Status, string Body)> RustHomeStatsAsync() => ("200 OK", await OnFfmpegUiAsync(Measure));

    private static unsafe string Measure()
    {
        byte* text = null;
        nuint length = 0;
        if (bale_debug_server_measure(&text, &length) != 0) return "unavailable\n";
        try { return System.Text.Encoding.UTF8.GetString(text, checked((int)length)); }
        finally { bale_ui_free(text, length); }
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
