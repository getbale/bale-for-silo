using System.Text.Json;
using Bale.Core;
using Bale.Core.Native;
using Bale.Xbox.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The host's side of a page while it is on screen, the shell's too: what it gets of the settings that the player reads, what a
/// screen reader reads of it, and the player that it starts (host.rs's <c>Request</c>). What it shows, reads, keeps and opens is
/// native/bale-app's.
/// </summary>
internal sealed partial class HostedPage
{
    private readonly PagesElement _element;
    private readonly HashSet<string> _parts;
    /// <summary>Null for a page that is nobody's: whoever is signed in can change under it.</summary>
    private readonly SiloClient? _client;
    private readonly string? _profile;

    /// <param name="wanted">window/host.rs's <c>Wanted</c>.</param>
    internal HostedPage(JsonElement wanted, PagesElement element)
    {
        _element = element;
        Page = new AppPage(wanted.GetProperty("page").GetUInt64());
        _parts = wanted.GetProperty("parts").EnumerateArray().Select(part => part.GetString()!).ToHashSet(StringComparer.Ordinal);
        Kind = Text(wanted, "kind")!;
        if (_parts.Contains("viewer")) _client = Session.Client;
        _profile = _client?.ProfileId;
    }

    internal AppPage Page { get; }

    /// <summary>Which page (native/bale-app/src/navigation/target.rs's <c>kind</c>), for the log.</summary>
    internal string Kind { get; }

    internal bool IsShell => Kind == "shell";

    internal bool IsTitle => _parts.Contains("playback");

    private bool IsSettings => _parts.Contains("on_this_xbox");

    /// <summary>It left the screen. Something that it asked for before may still come.</summary>
    private bool _wasLeft;

    /// <summary>The viewer it was opened for is still the one who is here.</summary>
    private bool IsForViewer => _client is null || (ReferenceEquals(_client, Session.Client) && _client.ProfileId == _profile);

    // ---- On and off the screen

    /// <summary>What the player's side knows of what the page starts with. The rest is Rust's.</summary>
    internal byte[] Attach() => AppPage.Attach(
        playback: IsTitle && _client is { } player ? Playback(player) : null,
        settings: IsSettings && _client is { } setter ? PlayerSettingsOf(setter) : null);

    internal void Close()
    {
        _wasLeft = true;
        _headStart = null;
    }

    // ---- What the page asks for

    /// <param name="isOnScreen">The viewer hasn't left the page.</param>
    /// <param name="isCurrent">It is for the viewer who is here.</param>
    internal void OnRequest(JsonElement request, bool isOnScreen, bool isCurrent)
    {
        var what = Text(request, "request");
        if (IsShell)
        {
            if (isOnScreen && isCurrent) OnShellRequest(what, request);
            return;
        }
        if (OnReadingRequest(what, request)) return;
        if (isOnScreen && isCurrent && OnTitleRequest(what, request)) return;
        if (IsSettings) OnSettingsRequest(what, request, isCurrent);
    }

    private void OnShellRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "bar_items":
                var items = request.GetProperty("items").EnumerateArray().Select(item => new BarItems.Item(
                    Text(item, "kind") switch
                    {
                        "tab" => BarItems.ItemKind.Tab,
                        "avatar" => BarItems.ItemKind.Avatar,
                        _ => BarItems.ItemKind.Row,
                    },
                    Text(item, "name")!, Is(item, "selected"))).ToArray();
                _element.Bar.Announce(items, Whole(request, "focused") ?? -1);
                break;
        }
    }

    /// <summary>What a screen reader reads of the page.</summary>
    private bool OnReadingRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "page":
                _element.Page.Title = Text(request, "title")!;
                return true;
            case "names":
                _element.Page.SetItems(request.GetProperty("names").EnumerateArray().Select(name => name.GetString()!), Is(request, "append"));
                return true;
            case "focused":
                _element.Page.FocusChanged(Whole(request, "index") ?? -1, Text(request, "name")!);
#if DEBUG_SERVER
                if (Kind is "settings" or "home-sections" or "accounts") DebugServer.RecordFocus(RustUi.Describe(Page));
#endif
                return true;
            case "focused_field":
                _element.Page.FieldFocused(Text(request, "name")!, Text(request, "text")!, Is(request, "is_password"),
                    Is(request, "takes_text") ? value => Page.Tell("field_text", json => json.WriteString("text", value)) : null);
                return true;
            default:
                return false;
        }
    }

    private static string? Text(JsonElement json, string name) => json.GetProperty(name).GetString();

    private static bool Is(JsonElement json, string name) => json.GetProperty(name).GetBoolean();

    private static int? Whole(JsonElement json, string name) =>
        json.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetInt32() : null;
}
