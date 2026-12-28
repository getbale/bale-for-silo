using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// The app's log, bale.log in the app's LocalState folder (scripts/xbox-logs.sh reads it). Rust writes it, in every build: its form, its
/// limits and what it may hold are native/bale-core/src/app_log.rs's. From any thread, from the app's first line on.
/// </summary>
internal static unsafe class Log
{
    private const string Library = "bale_native";
#if DEBUG_SERVER
    private const bool DebugServerBuild = true;
#else
    private const bool DebugServerBuild = false;
#endif

    public static void Info(string message) => Write(isError: false, message);

    /// <summary>
    /// The failure, led by the HTTP status an API failure's message lacks (LogRedaction.Describe). The server's problem
    /// detail is debug-server builds only.
    /// </summary>
    public static void Error(string context, Exception ex) =>
        Write(isError: true, $"{context}: {LogRedaction.Describe(ex, includeDetail: DebugServerBuild)}{ex}");

#if DEBUG_SERVER
    /// <summary>
    /// INFO lines in order, with nobody else's in between and one file append: the debug frame log writes about 60 a second, in
    /// batches from its drain thread.
    /// </summary>
    public static void Lines(IReadOnlyList<string> messages)
    {
        var text = Encoding.UTF8.GetBytes(string.Join('\n', messages));
        try
        {
            fixed (byte* lines = text) bale_app_log_lines(lines, (nuint)text.Length);
        }
        catch (TypeLoadException) { }
    }
#endif

    private static void Write(bool isError, string message)
    {
        // Never empty, or there would be no pointer to it.
        var text = Encoding.UTF8.GetBytes(message + "\n");
        try
        {
            fixed (byte* line = text) bale_app_log_write(isError ? 1 : 0, line, (nuint)text.Length - 1);
        }
        catch (TypeLoadException)
        {
            // No library, or one without a log: nothing of the app is drawn then, and logging must not be what takes it down.
        }
    }

    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_log_write(int isError, byte* text, nuint length);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_log_lines(byte* text, nuint length);
#endif
}
