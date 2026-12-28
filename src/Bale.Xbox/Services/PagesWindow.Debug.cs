#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>What the debug server asks of the window.</summary>
internal static unsafe partial class PagesWindow
{
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_describe(byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_shell_stats(ulong app, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);

    // What the pages were called when each was XAML's: scripts read these.
    internal const string DebugShell = "ShellPage", DebugPage = "RustAppPage";

    /// <summary>The page that the viewer sees, or the shell while it has none.</summary>
    internal static string? DebugPageName =>
        InPlayersPlace is { } page ? page.GetType().Name : _page is not null ? DebugPage : _shell is not null ? DebugShell : null;

    /// <summary>The shell's bar is on screen.</summary>
    internal static bool DebugHasShell => InPlayersPlace is null && DebugScreen is "shell";

    /// <summary>The page that Rust draws on screen, but for the shell; null under the player.</summary>
    internal static HostedPage? DebugDrawnPage => InPlayersPlace is null ? _page : null;

    internal static string DebugDescribePage() => DebugDrawnPage is { } page ? RustUi.Describe(page.Page) : string.Empty;

    private static string? DebugScreen => DebugWindow()?.GetProperty("screen").GetString();

    /// <summary>What the DLL knows the page on screen by; 0 without one.</summary>
    internal static ulong DebugPageHandle =>
        DebugOpenPage() is { } page && page.GetProperty("handle") is { ValueKind: JsonValueKind.Number } handle ? handle.GetUInt64() : 0;

    /// <summary>Why the page on screen couldn't be drawn; null when it could.</summary>
    internal static string? DebugOpenFailure => DebugOpenPage() is not { } page ? null
        : page.GetProperty("handle").ValueKind == JsonValueKind.Null ? "nothing of the page could be drawn"
        : !page.GetProperty("is_failed").GetBoolean() ? null
        : RustUi.FailsOpens ? "page open forced to fail by rust-pages?fail=on" : "the page couldn't be drawn, and says so";

    private static JsonElement? DebugOpenPage() =>
        DebugWindow()?.GetProperty("page") is { ValueKind: JsonValueKind.Object } page ? page : null;

    /// <summary>What is on screen (window/abi.rs's <c>describe</c>); null when it can't say.</summary>
    private static JsonElement? DebugWindow()
    {
        if (!_isOpen) return null;
        byte* text = null;
        nuint length = 0;
        if (bale_app_window_describe(&text, &length) != 0) return null;
        try
        {
            var reader = new Utf8JsonReader(new ReadOnlySpan<byte>(text, checked((int)length)));
            return JsonElement.ParseValue(ref reader);
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

    // ---- The shell

    /// <summary>What the shell draws and what has focus in it.</summary>
    internal static string DebugShellStats()
    {
        byte* text = null;
        nuint length = 0;
        if (bale_app_shell_stats(_shell?.Page.Id ?? 0, &text, &length) != 0) return "rust-shell: unavailable\n";
        try
        {
            return System.Text.Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

    /// <summary>POST /rust-shell?fail=on|off: the bar fails; or it may open again, as after any page.</summary>
    internal static void DebugFailShell(bool isOn)
    {
        RustUi.FailShell(isOn);
        if (!isOn && DebugHasShell) _shell?.Page.Tell("page_shown");
    }

    /// <summary>POST /rust-shell?offline=on|off: the bar's offline pill, without a server that stops answering.</summary>
    internal static void DebugOffline(bool isOffline) =>
        _shell?.Page.Tell("reachability", json => json.WriteBoolean("is_offline", isOffline));

    // ---- Where the debug server goes

    /// <summary>What comes into the player's place is <see cref="RustHomePage"/>.</summary>
    private static bool _debugComesHome;

    /// <summary>`rust-home open`.</summary>
    internal static void DebugOpenRustHome()
    {
        _debugComesHome = true;
        Tell(WindowEvent.DebugPlayer());
    }

    /// <summary>`rust-home close`.</summary>
    internal static void DebugCloseRustHome() => Tell(WindowEvent.PlayerLeft());

    /// <summary>The page hears that the host couldn't open another account. False: this isn't Change account.</summary>
    internal static bool DebugFailAccountChange()
    {
        if (DebugDrawnPage is not { Kind: "change-account" }) return false;
        Tell(WindowEvent.DebugFailAccountChange());
        return true;
    }
}
#endif
