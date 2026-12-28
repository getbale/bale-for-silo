using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Windows.UI.Core;

namespace Bale.Xbox.Services;

/// <summary>
/// What Rust asks of the window (native/bale-app/src/window/host.rs's <c>Ask</c>): inside a call to the DLL, which this may call in
/// turn. Some of it is answered before it returns. The names are held to window.json's and navigation.json's (AppWindowTests).
/// </summary>
internal static unsafe partial class PagesWindow
{
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_window_answer(byte* json, nuint length);

    /// <summary>The pages that are on screen: the shell, and the page under its bar or in its place.</summary>
    private static HostedPage? _shell, _page;
    /// <summary>The pages that were left in this turn: something they asked for before may still come.</summary>
    private static readonly Dictionary<ulong, HostedPage> LeftPages = [];

    internal static HostedPage? PageOnScreen => _page;

    [UnmanagedCallersOnly]
    private static void OnAsk(byte* text, nuint length)
    {
        try
        {
            var reader = new Utf8JsonReader(new ReadOnlySpan<byte>(text, checked((int)length)));
            if (Do(JsonElement.ParseValue(ref reader)) is not { } answer) return;
            fixed (byte* json = answer) bale_app_window_answer(json, (nuint)answer.Length);
        }
        catch (Exception ex)
        {
            // An exception must not cross into Rust.
            Log.Error("what the window asks", ex);
        }
    }

    /// <returns>The answer to what has one.</returns>
    private static byte[]? Do(JsonElement ask)
    {
        switch (ask.GetProperty("ask").GetString())
        {
            case "call":
                return Call(ask);
            case "device":
                return WindowAnswer.Device(DeviceIdentity.Current());
            case "session":
                Session.Follow();
                break;
            case "facts":
                return Facts(ask);
            case "attach":
                return Attach(ask);
            case "player_back":
                return WindowAnswer.Done(PlayerTakesBack());
            case "request":
                Request(ask);
                break;
            case "closed":
                Closed(Page(ask));
                break;
            case "take_focus":
                TakeFocus();
                break;
            case "reads":
                Reads(ask.GetProperty("whose").GetString()!);
                break;
            case "player_comes":
                PlayerComes();
                break;
            case "player_leaves":
                PlayerLeaves();
                break;
            case "player_is_gone":
                PlayerIsGone();
                break;
            case "cannot_draw":
                CannotDraw(ask.GetProperty("page") is { ValueKind: JsonValueKind.Number } page ? page.GetUInt64() : null);
                break;
            case "settled":
                Settled();
                break;
            case "close_player":
                ClosePlayer(ask.GetProperty("leave").GetUInt64());
                break;
            case "collect":
                Collect(ask.GetProperty("leave").GetUInt64(), TimeSpan.FromMilliseconds(ask.GetProperty("wait_ms").GetUInt64()));
                break;
            case "release_idle":
                PlaybackResources.ReleaseIdle(Text(ask, "why")!);
                break;
            case "left":
                EndLeave(ask.GetProperty("leave").GetUInt64());
                break;
            case "read_audio_output":
                DolbyOutputProbe.Refresh();
                break;
            case "player_goes_back":
                PlayerGoesBack();
                break;
            case "network":
                return ConnectionSpeedService.Network();
            case "connection":
                ConnectionSpeedService.Follow(ask);
                break;
            case "read_playback_settings":
                ConnectionSpeedService.ReadPlaybackSettings();
                break;
            case "local_day":
                return WindowAnswer.LocalDay(DateTimeOffset.FromUnixTimeSeconds(ask.GetProperty("time").GetInt64()), TimeZoneInfo.Local);
        }
        return null;
    }

    private static ulong Page(JsonElement ask) => ask.GetProperty("page").GetUInt64();

    private static string? Text(JsonElement json, string name) => json.GetProperty(name).GetString();

    private static bool Is(JsonElement json, string name) => json.GetProperty(name).GetBoolean();

    // ---- The pages

    /// <summary>What only this Xbox knows of what a new page starts with.</summary>
    private static byte[]? Facts(JsonElement ask)
    {
        if (Session.Client is not { } client) return null;
        switch (Text(ask, "of"))
        {
            case "library":
                var library = new LibraryBrowseSettings(client, Text(ask, "library_id")!, Text(ask, "media_type"));
                return WindowAnswer.LibraryFacts(library.Filter, library.Preserve);
            case "calendar":
                return WindowAnswer.CalendarFacts(StoredSettings.CalendarFilter, CultureInfo.CurrentUICulture);
            default:
                return null;
        }
    }

    /// <summary>A page comes on screen.</summary>
    private static byte[] Attach(JsonElement ask)
    {
        IsNotUndrawn(Page(ask));
        TellColours();
        var page = new HostedPage(ask, _element!);
        LeftPages.Remove(page.Page.Id);
        if (page.IsShell) _shell = page;
        else
        {
            _page = page;
            _element!.Page.Reset();
            if (page.IsTitle) _savedTracks = null;
        }
#if DEBUG_SERVER
        DebugNotePage(page);
#endif
        return page.Attach();
    }

    private static void Closed(ulong id)
    {
        IsNotUndrawn(id);
        HostedPage page;
        if (_shell is { } shell && shell.Page.Id == id)
        {
            page = shell;
            _shell = null;
            _element!.Bar.Release();
        }
        else if (_page is { } open && open.Page.Id == id)
        {
            page = open;
            _page = null;
            _element!.Page.Reset();
        }
        else return;
        page.Close();
        LeftPages[id] = page;
        // What it asked for is before this in the thread's queue.
        _ = _root!.Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
        {
            if (LeftPages.TryGetValue(id, out var left) && ReferenceEquals(left, page)) LeftPages.Remove(id);
        });
    }

    private static HostedPage? Hosted(ulong id) =>
        _page?.Page.Id == id ? _page : _shell?.Page.Id == id ? _shell : LeftPages.GetValueOrDefault(id);

    private static void Request(JsonElement ask) =>
        Hosted(Page(ask))?.OnRequest(ask.GetProperty("request"), Is(ask, "is_on_screen"), Is(ask, "is_current"));

    private static void Reads(string whose)
    {
#if DEBUG_SERVER
        DebugNoteReads(isBar: whose == "bar");
#endif
        _element!.Reads = whose switch
        {
            "bar" => DrawnPart.Bar,
            "layer" => DrawnPart.Layer,
            _ => DrawnPart.Page,
        };
    }
}
