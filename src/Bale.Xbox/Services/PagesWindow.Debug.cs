#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>What the debug server asks of the window, and what the window notes for its navlog.</summary>
internal static unsafe partial class PagesWindow
{
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_window_describe(byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_shell_stats(ulong app, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);

    // What the pages and their elements were called when each was XAML's: scripts read these.
    internal const string DebugShell = "ShellPage", DebugPage = "RustAppPage";
    private const string DebugShellElement = "ShellFocusHost#RustShellFocus", DebugPageElement = "RustGridHost#Host";

    /// <summary>The page that the viewer sees, or the shell while it has none.</summary>
    internal static string? DebugPageName =>
        InPlayersPlace is { } page ? page.GetType().Name : _page is not null ? DebugPage : _shell is not null ? DebugShell : null;

    /// <summary>What has the whole screen.</summary>
    internal static string? DebugScreenName => InPlayersPlace?.GetType().Name ?? (DebugHasShell ? DebugShell : DebugPageName);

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

    private static string DebugShellLine(int line) =>
        _shell is { } shell && RustUi.Describe(shell.Page).Split('\n') is var lines && line < lines.Length ? lines[line] : string.Empty;

    /// <summary>One of the values in the second line of the shell's description, or none.</summary>
    private static string DebugShellValue(string name, string? before)
    {
        var line = DebugShellLine(1);
        var start = line.IndexOf(name, StringComparison.Ordinal);
        if (start < 0) return "none";
        var end = before is null ? line.Length : line.LastIndexOf(before, StringComparison.Ordinal);
        return end > start + name.Length ? line[(start + name.Length)..end] : "none";
    }

    /// <summary>The title of the selected tab, or none.</summary>
    internal static string DebugTab => DebugShellValue("tab=", " tabs=");

    /// <summary>A new shell has asked for Home, which is on screen and read.</summary>
    internal static bool DebugHomeReady => DebugHasShell && DebugShellValue("root=", null) == "home" && DebugDrawnPage is { Kind: "home" }
        && DebugDescribePage() is { Length: > 0 } shown && !shown.Contains("state=loading", StringComparison.Ordinal);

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

    // ---- Focus

    /// <summary>The element of all that is drawn, by what has the focus in it; null when it is another element's.</summary>
    internal static string? DebugFocusElement =>
        ReferenceEquals(FocusManager.GetFocusedElement(), _element) ? _element!.Reads == DrawnPart.Bar ? DebugShellElement : DebugPageElement : null;

    /// <summary>Where focus is in the shell's bar; null when it isn't there.</summary>
    internal static string? DebugBarFocus =>
        DebugFocusElement == DebugShellElement && DebugShellLine(0) is { Length: > 0 } focus ? focus : null;

    /// <summary>What has the focus of what is drawn, as Narrator hears it.</summary>
    internal static string DebugFocusedName => DebugFocusElement != DebugPageElement ? string.Empty
        : _element!.Reads == DrawnPart.Layer ? _element.Layer.FocusedName : _element.Page.FocusedName;

    /// <summary>What an element is called in the debug server's texts.</summary>
    internal static string DebugNameOf(FrameworkElement element) => !ReferenceEquals(element, _element)
        ? element.GetType().Name + (string.IsNullOrEmpty(element.Name) ? string.Empty : "#" + element.Name)
        : element is PagesElement { Reads: DrawnPart.Bar } ? DebugShellElement : DebugPageElement;

    /// <summary>False for a player that was left, which can still fade out in the window's tree.</summary>
    internal static bool DebugIsOnScreen(FrameworkElement element) => element is not Frame frame || !LeftPlayers.Contains(frame);

    // ---- What the navlog says

    private static bool _debugBarHasFocus;
    private static readonly HashSet<ulong> DebugSeen = [];

    private static void DebugNoteReads(bool isBar)
    {
        if (_debugBarHasFocus && !isBar)
        {
            var element = FocusManager.GetFocusedElement() as FrameworkElement;
            var name = element is null ? "nothing" : ReferenceEquals(element, _element) ? nameof(RustGridHost) : element.GetType().Name;
            DebugNavigationHistory.Shared.Add("focus", "shell left to " + name);
        }
        _debugBarHasFocus = isBar;
    }

    /// <summary>What comes on screen, and since when.</summary>
    private static (string Name, long Since, bool IsShell)? _debugComes;

    /// <summary>The page's fade is over: how long the viewer waited for it, the fade included (300 ms).</summary>
    private static void DebugNoteSettled()
    {
        if (_debugComes is not { } comes) return;
        _debugComes = null;
        Log.Info($"the window: {comes.Name} settled after {Environment.TickCount64 - comes.Since} ms");
    }

    private static void DebugNotePage(HostedPage page)
    {
        var mode = DebugSeen.Add(page.Page.Id) ? "New" : "Back";
        // The shell comes with the page under its bar, which is the one to name.
        var since = !page.IsShell && _debugComes is { IsShell: true } shell ? shell.Since : Environment.TickCount64;
        _debugComes = ($"{page.Kind} {mode}", since, page.IsShell);
        var name = page.IsShell ? DebugShell : DebugPage;
        DebugArtworkLoads.Begin(page.Kind switch
        {
            "home" => "Home",
            "foryou" => "ForYou",
            "recommended" => "LibraryLanding",
            _ => name,
        } + "/" + mode);
        DebugNavigationHistory.Shared.Add("page", $"{name} mode={mode} {(page.IsShell ? string.Empty : page.IsTitle ? DebugTitleParameters(page) : page.Kind)}".TrimEnd());
    }

    private static string DebugTitleParameters(HostedPage page)
    {
        var state = DebugTitleState.Read(RustUi.Describe(page.Page));
        return $"content={DebugNavigationHistory.Identity(state.Content ?? "none")} episode={DebugNavigationHistory.Identity(state.Episode ?? "none")}"
            + (state.Library is { } library ? $" library={DebugNavigationHistory.Identity(library)}" : string.Empty);
    }

    private static void DebugNotePlayer(Page page)
    {
        var name = page.GetType().Name;
        DebugArtworkLoads.Begin(name + "/New");
        var film = page is PlayerPage { DebugPlays: var (content, file) }
            ? $"content={DebugNavigationHistory.Identity(content)} file={DebugNavigationHistory.Identity(file)}" : string.Empty;
        DebugNavigationHistory.Shared.Add("page", $"{name} mode=New {film}".TrimEnd());
    }

    /// <param name="whose">Who had the key: 1 the page, 2 the bar, 3 what is open over them (window/abi.rs's <c>key_code</c>).</param>
    private static void DebugNoteKey(KeyRoutedEventArgs e, bool isDown, RustUi.KeyReply reply, int whose, bool wasDropped)
    {
        var way = isDown ? "down" : "up";
        var line = whose switch
        {
            1 when wasDropped => $"rust page {e.OriginalKey} up dropped (press went elsewhere)",
            1 => $"rust page {e.OriginalKey} {way} reply={(int)reply}",
            2 when isDown && reply != RustUi.KeyReply.NotHandled => DebugBarKeyLine(e.Key, reply),
            3 => $"over the page {e.OriginalKey} {way} reply={(reply == RustUi.KeyReply.NotHandled ? "NotHandled" : "Handled")}",
            _ => null,
        };
        if (line is not null) DebugNavigationHistory.Shared.Add("key", line);
    }

    /// <summary>A press in the bar says where focus is after it: <c>shell Right -> tab2 menu=none reply=1</c>.</summary>
    private static string DebugBarKeyLine(VirtualKey key, RustUi.KeyReply reply)
    {
        var focus = DebugShellLine(0).Replace("rust shell ", string.Empty, StringComparison.Ordinal);
        return $"shell {(key is VirtualKey.Space ? VirtualKey.Enter : key)} -> {(focus.Length == 0 ? "nothing" : focus)} reply={(int)reply}";
    }

    // ---- Where the debug server goes

    /// <summary>Opens the player with a file that no server knows, whatever is on screen.</summary>
    internal static void DebugOpenFile(DebugPlayUrlRequest file)
    {
        PlayerHost.DebugPrepare(file.Detail(), PlayerDebugAnswer.File(DebugPlayUrlRequest.FileId, file.StartSeconds, file.Plan(),
            file.SubtitleStream, DebugAv1ClaimSwitch.MaxHeight));
        PlayerPage.DebugFile = file;
        try { Tell(WindowEvent.DebugPlayer()); }
        finally { PlayerPage.DebugFile = null; }
    }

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

    /// <summary>Opens a title, as the pages do. Null: no title's page came.</summary>
    internal static HostedPage? DebugOpenTitle(string id)
    {
        Tell(WindowEvent.DebugTitle(id));
        return DebugDrawnPage is { IsTitle: true } page ? page : null;
    }

    /// <summary>For a title's page: the debug server's `open` and `play` on it.</summary>
    internal static DebugTitleNavigation DebugTitle(HostedPage page, SiloClient client)
    {
        string Shown() => ReferenceEquals(_page, page) && InPlayersPlace is null && ReferenceEquals(Session.Client, client)
            ? RustUi.Describe(page.Page) : string.Empty;
        return new(client, library: null, Shown, page.Page.Tell, () => RustUi.FocusFirstAction(DebugPageHandle));
    }

    /// <summary>The page hears that the host couldn't open another account. False: this isn't Change account.</summary>
    internal static bool DebugFailAccountChange()
    {
        if (DebugDrawnPage is not { Kind: "change-account" }) return false;
        Tell(WindowEvent.DebugFailAccountChange());
        return true;
    }
}
#endif
