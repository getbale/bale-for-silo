#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    // App lifetime, not player lifetime: commands also configure the next player when none is open. Rust fills the pane by it.
    internal static DebugStatsRowFilter StatsRowFilter { get; } = new();

    private static Task<(string Status, string Body)> FrameTraceAsync(bool reset = false) => OnStatsUiAsync(() =>
        ReadFrameTrace(reset) is { } trace ? ("200 OK", trace) : ("409 Conflict", "no active player page\n"));

    private static Task<(string Status, string Body)> StatsRowsAsync(string? action, string? labels) => OnStatsUiAsync(() =>
    {
        // Null: there is no player.
        var rows = ReadRowLabels();
        if (!StatsRowFilter.TryApply(action, labels, rows ?? [], out var unknown))
            return ("400 Bad Request", DebugStatsRowFilter.Usage + "\n");
        if (action != "list") HideRows(StatsRowFilter);
        var body = rows is null ? "no active player page\n" : StatsRowFilter.DescribeLabels(rows);
        if (action != "list")
            body = "Overlay rows updated (memory only; resets on app restart)\n" + body
                + "Unknown labels: " + (unknown.Count == 0 ? "none" : string.Join(", ", unknown)) + "\n";
        return ("200 OK", body);
    });

    private static async Task<(string Status, string Body)> OnStatsUiAsync(Func<(string Status, string Body)> action)
    {
        try
        {
            // The general debug dispatcher formats exception messages, which may contain media URLs.
            return await OnFfmpegUiAsync(action);
        }
        catch (Exception ex)
        {
            var failure = $"debug stats failed hr=0x{unchecked((uint)ex.HResult):X8}\n";
            Log.Info(failure.TrimEnd());
            return ("500 Internal Server Error", failure);
        }
    }

    // ---- What Rust has of the player (native/bale-native/src/debug_server_abi.rs). UI thread.

    private static unsafe string[]? ReadRowLabels()
    {
        byte* text = null;
        nuint length = 0;
        return bale_debug_server_rows(&text, &length) == 0 ? JsonSerializer.Deserialize(Take(text, length), DebugStatsJson.Default.StringArray) : null;
    }

    private static unsafe string? ReadFrameTrace(bool reset)
    {
        byte* text = null;
        nuint length = 0;
        return bale_debug_server_frame_trace(reset ? 1u : 0u, &text, &length) == 0 ? Take(text, length) : null;
    }

    private static unsafe void HideRows(DebugStatsRowFilter filter)
    {
        var labels = JsonSerializer.SerializeToUtf8Bytes(filter.Labels, DebugStatsJson.Default.StringArray);
        fixed (byte* text = labels) bale_debug_server_hide_rows(filter.IsOnly ? 1u : 0u, text, (nuint)labels.Length);
    }

    private static unsafe string Take(byte* text, nuint length)
    {
        try { return Encoding.UTF8.GetString(text, checked((int)length)); }
        finally { bale_ui_free(text, length); }
    }

    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_debug_server_rows(byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_debug_server_hide_rows(uint only, byte* labels, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_debug_server_frame_trace(uint resets, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe void bale_ui_free(byte* text, nuint length);

    [JsonSerializable(typeof(string[]))]
    private sealed partial class DebugStatsJson : JsonSerializerContext;
}
#endif
