using System.Text.Json;
using Bale.Core.Native;
using Bale.Xbox.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The host's side of a page while it is on screen, the shell's too: what a screen reader reads of it (host.rs's
/// <c>Request</c>). All else is native/bale-app's.
/// </summary>
internal sealed class HostedPage
{
    private readonly PagesElement _element;

    internal HostedPage(ulong id, string kind, PagesElement element)
    {
        _element = element;
        Page = new AppPage(id);
        Kind = kind;
    }

    internal AppPage Page { get; }

    /// <summary>Which page (native/bale-app/src/navigation/target.rs's <c>kind</c>).</summary>
    internal string Kind { get; }

    internal bool IsShell => Kind == "shell";

    internal bool IsTitle => Kind == "title";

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
        OnReadingRequest(what, request);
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
    private void OnReadingRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "page":
                _element.Page.Title = Text(request, "title")!;
                break;
            case "names":
                _element.Page.SetItems(request.GetProperty("names").EnumerateArray().Select(name => name.GetString()!), Is(request, "append"));
                break;
            case "focused":
                _element.Page.FocusChanged(Whole(request, "index") ?? -1, Text(request, "name")!);
#if DEBUG_SERVER
                if (Kind is "settings" or "home-sections" or "accounts") DebugServer.RecordFocus(RustUi.Describe(Page));
#endif
                break;
            case "focused_field":
                _element.Page.FieldFocused(Text(request, "name")!, Text(request, "text")!, Is(request, "is_password"),
                    Is(request, "takes_text") ? value => Page.Tell("field_text", json => json.WriteString("text", value)) : null);
                break;
        }
    }

    private static string? Text(JsonElement json, string name) => json.GetProperty(name).GetString();

    private static bool Is(JsonElement json, string name) => json.GetProperty(name).GetBoolean();

    private static int? Whole(JsonElement json, string name) =>
        json.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetInt32() : null;
}
