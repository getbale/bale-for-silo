#if DEBUG_SERVER
using Bale.Xbox.Services;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>What the debug server asks of the shell.</summary>
public sealed partial class ShellPage
{
    /// <summary>The page that the shell asked for last (shell/root.rs's <c>Root</c>); null for a new shell.</summary>
    private string? _debugRoot;

    /// <summary>An old Home, still there from before, must not satisfy a new home command.</summary>
    internal bool DebugHomeReady => _debugRoot == "home" && ContentPage is RustAppPage { DebugHomeLoaded: true };

    /// <summary>
    /// The cached shell came back on Back (Detail, Settings, the player…) and keeps its tabs and content: the case the
    /// re-entry ablations act on (docs/ui-memory.md, "Home re-entry bisect"). False after any other navigation.
    /// </summary>
    internal bool DebugIsReentry { get; private set; }

    /// <summary>
    /// Called by PageFrame's Navigated handler and by OnNavigatedTo, whichever the Frame runs first; both compute the
    /// same answer from the same inputs.
    /// </summary>
    internal bool DebugNoteNavigation(NavigationMode mode) => DebugIsReentry = mode == NavigationMode.Back && _shell is not null;

    /// <summary>The title of the selected tab, or none.</summary>
    internal string DebugTab
    {
        get
        {
            var shown = DebugLine(1);
            var end = shown.LastIndexOf(" tabs=", StringComparison.Ordinal);
            return end > "tab=".Length && shown.StartsWith("tab=", StringComparison.Ordinal) ? shown["tab=".Length..end] : "none";
        }
    }

    /// <summary>Where focus is in the bar; null without a bar.</summary>
    internal string? RustShellFocusText() => DebugLine(0) is { Length: > 0 } focus ? focus : null;

    private string DebugLine(int line) =>
        _shell is { } shell && RustUi.DescribeApp(shell).Split('\n') is var lines && line < lines.Length ? lines[line] : string.Empty;

    internal static string DebugStats() => RustUi.ShellStats(Current?._shell);

    /// <summary>POST /rust-shell?fail=on|off: the bar fails; or it may open again, as after any page.</summary>
    internal static void DebugFail(bool isOn)
    {
        RustUi.FailShell(isOn);
        if (!isOn) Current?._shell?.Tell("page_shown");
    }

    /// <summary>POST /rust-shell?offline=on|off: the bar's offline pill, without a server that stops answering.</summary>
    internal static void DebugOffline(bool isOffline) =>
        Current?._shell?.Tell("reachability", json => json.WriteBoolean("is_offline", isOffline));

    /// <summary>POST /show/requests-sample: the Requests page with built-in rows, whatever the server's capability.</summary>
    internal bool OpenRequestsSample()
    {
        if (_shell is null || ContentPage is RustAppPage { ShowsRequests: true }) return false;
        _shell.Tell("show_requests_sample");
        return true;
    }
}
#endif
