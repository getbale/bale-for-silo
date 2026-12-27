using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

/// <summary>What the shell asks for (host.rs's <c>Request</c>): the page under its bar, the pages over it, and signing out.</summary>
public sealed partial class ShellPage
{
    /// <summary>The viewer whom the shell was made for is still the one who is here.</summary>
    private bool IsForViewer => _client is { } client && ReferenceEquals(client, Session.Client) && client.ProfileId == _profile;

    private void OnRequest(JsonElement request)
    {
        // What it asked for before something else covered it, or the viewer left, is over.
        if (!ReferenceEquals(Current, this) || !IsForViewer || _client is not { } client) return;
        switch (request.GetProperty("request").GetString())
        {
            case "show_root":
                ShowRoot(client, request.GetProperty("root"));
                break;
            case "enter_root":
                EnterRoot(Text(request, "entry")!);
                break;
            case "open_over":
                OpenOver(client, request.GetProperty("page"));
                break;
            case "focus_page":
                FocusBar();
                break;
            case "bar_items":
                Announce(request);
                break;
            case "profile_gone":
                Session.ReturnToProfilePicker(client, Text(request, "id")!);
                break;
            case "profile_count":
                Session.RecordProfileCount(client, request.GetProperty("count").GetInt32());
                break;
            case "sign_out":
                OverlayLayer.AskToSignOut(this, async removesServer => await SignOutAsync(removesServer), () => _shell?.Tell("stays"));
                break;
        }
    }

    private static string? Text(JsonElement json, string name) => json.GetProperty(name).GetString();

    // ---- The page under the bar

    private void ShowRoot(SiloClient client, JsonElement root)
    {
        var kind = Text(root, "root")!;
        if (EntryOf(client, kind, root) is not { } entry) return;
#if DEBUG_SERVER
        _debugRoot = kind;
#endif
        ContentFrame.Navigate(typeof(RustAppPage), entry);
        ContentFrame.BackStack.Clear();
    }

    private static RustAppEntry? EntryOf(SiloClient client, string kind, JsonElement root) => kind switch
    {
        "home" => RustAppEntry.Home(client),
        "recommended" => RustAppEntry.Recommended(Text(root, "library_id")!, Text(root, "title")!, Text(root, "media_scope"), client),
        "grid" => GridEntry(client, root.GetProperty("source")),
        "for_you" => RustAppEntry.ForYou(client),
        "calendar" => RustAppEntry.Calendar(client),
        "search" => RustAppEntry.Search(client),
        "requests" => RustAppEntry.Requests(client),
#if DEBUG_SERVER
        "requests_sample" => RustAppEntry.RequestsSample(client),
#endif
        _ => null,
    };

    /// <summary>A library's Browse keeps its Sort and Filter on this Xbox.</summary>
    private static RustAppEntry GridEntry(SiloClient client, JsonElement source)
    {
        var settings = Text(source, "kind") == "library"
            ? new LibraryBrowseSettings(client, Text(source, "library_id")!, Text(source, "media_type"))
            : null;
        return RustAppEntry.Grid(new GridSource(source.GetRawText()), client, settings);
    }

    /// <param name="entry">shell/root.rs's <c>Entry</c>.</param>
    private void EnterRoot(string entry)
    {
        if (ContentPage is not RustAppPage page) return;
        switch (entry)
        {
            case "down":
                page.Enter();
                break;
            case "restore":
                page.RestoreFocus();
                break;
            case "again":
                page.EnterAgain(isFallback: false);
                break;
            case "again_as_fallback":
                page.EnterAgain(isFallback: true);
                break;
        }
    }

    // ---- The pages over the shell

    private void OpenOver(SiloClient client, JsonElement page)
    {
        if (!ReferenceEquals(Frame.Content, this)) return;
        switch (Text(page, "over"))
        {
            case "history":
                Frame.Navigate(typeof(RustAppPage), RustAppEntry.Grid(GridSource.History(), client));
                break;
            case "settings":
                Frame.Navigate(typeof(RustAppPage), RustAppEntry.Settings(client));
                break;
            case "change_account":
                Frame.Navigate(typeof(RustAppPage), RustAppEntry.ChangeAccount());
                break;
            case "profiles":
                Session.SwitchProfile(Frame, page.GetProperty("adds").GetBoolean());
                break;
        }
    }

    /// <summary>Back from the player returns here.</summary>
    internal void OpenPlayer(PlayerRequest request) => Frame.Navigate(typeof(PlayerPage), request);

    /// <summary>TvAppNavigation.kt keeps the server for Login unless the viewer explicitly removes it.</summary>
    private async Task SignOutAsync(bool removeServer)
    {
        _shell?.Tell("signing_out");
        await Session.SignOutAsync(removeServer);
        // Removal resolves the MRU survivor; keeping the entry returns to Login on the same server.
        if (Current == this && Session.Client is null) StartPage.Open(Frame);
    }

    // ---- Narrator

    private void Announce(JsonElement request)
    {
        var items = request.GetProperty("items").EnumerateArray().Select(item => new ShellFocusHost.Item(
            Text(item, "kind") switch
            {
                "tab" => ShellFocusHost.ItemKind.Tab,
                "avatar" => ShellFocusHost.ItemKind.Avatar,
                _ => ShellFocusHost.ItemKind.Row,
            },
            Text(item, "name")!, item.GetProperty("selected").GetBoolean())).ToArray();
        RustShellFocus.Announce(items, request.GetProperty("focused") is { ValueKind: JsonValueKind.Number } focused ? focused.GetInt32() : -1);
    }
}
