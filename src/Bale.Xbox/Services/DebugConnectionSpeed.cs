#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// `bale-debug.sh speed [check|test]`: what is known of the connection, a check, or Test speed. All of it is Rust's
/// (native/bale-native/src/app_abi/window/connection.rs).
/// </summary>
internal static class DebugConnectionSpeed
{
    private const string Library = "bale_native.dll";

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_test_connection(int isTest);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe int bale_app_window_describe_connection(byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe void bale_ui_free(byte* text, nuint length);

    internal static Task<string> DescribeAsync() => DebugServer.OnUiAsync(Describe);

    private static unsafe string Describe()
    {
        byte* text = null;
        nuint length = 0;
        if (bale_app_window_describe_connection(&text, &length) != 0) return "no window\n";
        try { return Encoding.UTF8.GetString(text, checked((int)length)); }
        finally { bale_ui_free(text, length); }
    }

    internal static async Task<string> TestAsync(string? mode)
    {
        if (mode == "check")
        {
            bale_app_window_test_connection(0);
            await Task.Delay(TimeSpan.FromSeconds(9));
            return await DescribeAsync();
        }
        if (mode != "test") return "mode must be check or test\n";
        // It comes back when the test is over, and what was found with it a moment later.
        var wasRun = await Task.Run(() => bale_app_window_test_connection(1)) != 0;
        await Task.Delay(TimeSpan.FromMilliseconds(200));
        return (!wasRun ? "Test speed not run (media active or no schedule)\n" : "") + await DescribeAsync();
    }
}
#endif
