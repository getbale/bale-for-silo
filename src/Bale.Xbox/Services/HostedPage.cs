using System.Globalization;
using System.Text.Json;
using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Xbox.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The host's side of a page while it is on screen, the shell's too: what it gets of this Xbox, and what it asks for that only the
/// app can do (host.rs's <c>Request</c>). What it shows, reads and opens is native/bale-app's. What a kind of page asks for has a
/// file of its own.
/// </summary>
internal sealed partial class HostedPage
{
    private readonly PagesElement _element;
    private readonly HashSet<string> _parts;
    private readonly bool _isSample;
    private readonly string? _closedProfile;
    private readonly LibraryBrowseSettings? _library;
    /// <summary>Null for a page that is nobody's: whoever is signed in can change under it.</summary>
    private readonly SiloClient? _client;
    private readonly string? _profile;
    /// <summary>Whose settings the page was given as the known ones (PlaybackSettingsFeed.KnownArtwork).</summary>
    private int _artworkGeneration;

    /// <param name="wanted">window/host.rs's <c>Wanted</c>.</param>
    internal HostedPage(JsonElement wanted, PagesElement element)
    {
        _element = element;
        Page = new AppPage(wanted.GetProperty("page").GetUInt64());
        _parts = wanted.GetProperty("parts").EnumerateArray().Select(part => part.GetString()!).ToHashSet(StringComparer.Ordinal);
        Kind = Text(wanted, "kind")!;
        _isSample = Is(wanted, "is_sample");
        _closedProfile = Text(wanted, "closed_profile");
        if (_parts.Contains("accent_text")) _client = Session.Client;
        _profile = _client?.ProfileId;
        if (_client is { } client && wanted.GetProperty("library") is { ValueKind: JsonValueKind.Object } library)
            _library = new LibraryBrowseSettings(client, Text(library, "library_id")!, Text(library, "media_type"));
    }

    internal AppPage Page { get; }

    /// <summary>Which page (native/bale-app/src/navigation/target.rs's <c>kind</c>), for the log.</summary>
    internal string Kind { get; }

    internal bool IsShell => _parts.Contains("viewer");

    internal bool IsTitle => _parts.Contains("playback");

    private bool IsSettings => _parts.Contains("on_this_xbox");

    /// <summary>It left the screen. Something that it asked for before may still come.</summary>
    private bool _wasLeft;

    /// <summary>The viewer it was opened for is still the one who is here. Who's watching is the account's, whichever profile is open.</summary>
    private bool IsForViewer => _client is null
        || (ReferenceEquals(_client, Session.Client) && (_client.ProfileId == _profile || _parts.Contains("last_viewer")));

    // ---- On and off the screen

    /// <summary>What the page starts with, and hears of from now on.</summary>
    internal byte[] Attach()
    {
        // First: another thread can change them while the page opens.
        FollowSaved();
        if (IsSettings) ConnectionSpeedService.Changed += OnConnectionChanged;
        if (IsShell) AppSession.Heard += OnSessionNews;
        var today = DateTime.Today;
        KnownArtwork? artwork = null;
        if (_client is { } reader && _parts.Contains("artwork"))
        {
            artwork = reader.Settings.KnownArtwork();
            _artworkGeneration = artwork.Generation;
        }
        return AppPage.Attach(_parts.Contains("accent_text") ? RustUi.AccentTextArgb() : 0, ProfileAccent.Mark, NumberFormatInfo.CurrentInfo,
            DateOnly.FromDateTime(today), viewer: IsShell && _client is { } viewer ? viewer.RequestsViewer : 0,
            time: _parts.Contains("local_time") ? LocalTime.Of(TimeZoneInfo.Local, CultureInfo.CurrentUICulture.DateTimeFormat) : null,
            artwork: artwork, playback: IsTitle && _client is { } player ? Playback(player) : null,
            tomorrow: _parts.Contains("tomorrow") ? new DateTimeOffset(today.AddDays(1)).ToUnixTimeSeconds() : null,
            lastViewer: _client is { } last && _parts.Contains("last_viewer") ? LastViewerOf(last) : null,
            xbox: IsSettings && _client is { } setter ? OnThisXboxOf(setter) : null,
            saved: _followed?.Snapshot, signIn: SignIn());
    }

    internal void Close()
    {
        _wasLeft = true;
        LeaveSaved();
        ConnectionSpeedService.Changed -= OnConnectionChanged;
        AppSession.Heard -= OnSessionNews;
        _countsRead?.Cancel();
        _accountRead?.Cancel();
        _rest?.Stop();
        _headStart = null;
    }

    private async void OnSessionNews(AppNews news)
    {
        if (news != AppNews.Reachability) return;
        try
        {
            await _element.Dispatcher.RunAsync(Windows.UI.Core.CoreDispatcherPriority.Normal, () =>
                Page.Tell("reachability", json => json.WriteBoolean("is_offline", AppSession.IsServerUnreachable)));
        }
        catch (Exception ex)
        {
            Log.Error("Offline indicator", ex);
        }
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
        if (OnReadingRequest(what, request) || OnAnyRequest(what, request)) return;
        if (isOnScreen && isCurrent && OnTitleRequest(what, request)) return;
        if (_parts.Contains("saved")) OnSavedRequest(what, request, isOnScreen);
        else if (IsSettings) OnSettingsRequest(what, request, isCurrent);
        else if (isOnScreen && isCurrent && !_isSample) OnProfileRequest(what, request);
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
            case "profile_count":
                Session.RecordProfileCount(_client!, request.GetProperty("count").GetInt32());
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

    /// <summary>What counts whether or not the page is still on screen.</summary>
    private bool OnAnyRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "save_setting" when Text(request, "setting") == "calendar_filter":
                StoredSettings.CalendarFilter = Text(request, "value");
                return true;
            case "keep_artwork":
                _client?.Settings.KeepArtwork(_artworkGeneration, request.GetProperty("artwork"));
                return true;
            case "save_filter":
                _library?.Save(request.GetProperty("filter").GetRawText());
                return true;
            case "preserve":
                _library?.SetPreserve(Is(request, "on"), request.GetProperty("filter").GetRawText());
                return true;
            case "prepare_at_rest":
                PrepareAtRest(request);
                return true;
            case "day":
                Page.TellDay(Text(request, "time")!);
                return true;
            case "warm_decoder":
                WarmDecoder(Text(request, "content_id")!, Text(request, "file"));
                return true;
            default:
                return false;
        }
    }

    private static string? Text(JsonElement json, string name) => json.GetProperty(name).GetString();

    private static bool Is(JsonElement json, string name) => json.GetProperty(name).GetBoolean();

    private static int? Whole(JsonElement json, string name) =>
        json.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetInt32() : null;

    internal static Uri? Picture(JsonElement profile) =>
        Uri.TryCreate(Text(profile, "picture"), UriKind.Absolute, out var picture) ? picture : null;
}
