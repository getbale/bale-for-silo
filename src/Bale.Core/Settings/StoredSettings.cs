using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Settings;

/// <summary>
/// The settings kept on this device, which Rust reads and writes (native/bale-core/src/app_storage): it knows their stored
/// names, their types and what a missing value means. A store that refuses throws <see cref="BaleCoreException"/>.
/// </summary>
public static class StoredSettings
{
    public static string DeviceId => Text(new("device_id"))!;

    /// <summary>The device-wide choice survives sign-out, as in ProfileLaunchPreferences.kt; a new TV asks.</summary>
    public static bool OpensLastProfile
    {
        get => YesNo(new("opens_last_profile"));
        set => Write(new("opens_last_profile"), json => json.WriteBooleanValue(value));
    }

    public static bool RememberOfferAnswered
    {
        get => YesNo(new("remember_offer_answered"));
        set => Write(new("remember_offer_answered"), json => json.WriteBooleanValue(value));
    }

    /// <summary>One of <see cref="SdrBrightness.Choices"/>; the default when the stored value can't be read or isn't one.</summary>
    public static int SdrWhiteNits
    {
        get => Read(new("sdr_white_nits")).GetInt32();
        set => Write(new("sdr_white_nits"), json => json.WriteNumberValue(value));
    }

    /// <summary><see cref="HardwareDecoding"/>; On when the stored value can't be read or isn't one.</summary>
    public static string HardwareDecodingMode
    {
        get => Text(new("hardware_decoding"))!;
        set => Write(new("hardware_decoding"), value);
    }

    /// <summary>CalendarViewModel remembers the Following / Trending / All view across launches.</summary>
    public static string? CalendarFilter
    {
        get => Text(new("calendar_filter"));
        set => Write(new("calendar_filter"), value);
    }

#if DEBUG_SERVER
    /// <summary>The layout comparison's switches (bale-debug.sh layout), for the next start.</summary>
    public static string? LayoutMargin
    {
        get => Text(new("layout_margin"));
        set => Write(new("layout_margin"), value);
    }

    public static string? LayoutText
    {
        get => Text(new("layout_text"));
        set => Write(new("layout_text"), value);
    }
#endif

    /// <param name="server">Without a slash at its end, as for the two below.</param>
    public static string? ServerName(string server) => Text(OfServer("server_name", server));

    public static void KeepServerName(string server, string name) => Write(OfServer("server_name", server), name);

    public static string? ServerMark(string server) => Text(OfServer("server_mark", server));

    public static void KeepServerMark(string server, string? address) => Write(OfServer("server_mark", server), address);

    /// <summary>Null when the server was never asked, empty when it has no accent.</summary>
    public static string? ServerAccent(string server) => Text(OfServer("server_accent", server));

    public static void KeepServerAccent(string server, string? accent) => Write(OfServer("server_accent", server), accent);

    /// <summary>Which login the player's journal belongs to (repository/SequencedPlayback.kt); made when there is none.</summary>
    public static string PlaybackLogin(string accountScope) => Text(OfAccount(accountScope))!;

    public static void RenewPlaybackLogin(string accountScope) => Write(OfAccount(accountScope), text: null);

    /// <summary>The library a multi-library tab is scoped to, per server, account, profile and tab (Skyline §8).</summary>
    /// <param name="inheritsAs">The vault key of an account taken over from an older version, which may inherit its choice.</param>
    public static string? LibraryOfTab(string accountScope, string? profile, string tab, string? inheritsAs) =>
        Text(new("library_of_tab", json =>
        {
            WriteTab(json, accountScope, profile, tab);
            json.WriteString("inherits_as", inheritsAs);
        }));

    public static void KeepLibraryOfTab(string accountScope, string? profile, string tab, string library) =>
        Write(new("library_of_tab", json => WriteTab(json, accountScope, profile, tab)), library);

    /// <summary>The profile's own accent, over its server's.</summary>
    public static string? ProfileAccent(string profileScope) => Text(OfProfile(profileScope));

    public static void KeepProfileAccent(string profileScope, string? accent) => Write(OfProfile(profileScope), accent);

    /// <summary>
    /// Settings › General › Top Menu › Show Audiobooks: the settings manifest's client_local <c>nav.show_audiobooks</c>
    /// (default off), which Android TV keeps on the device per account, profile and server (TvLibraryScopeStore.kt).
    /// </summary>
    public static bool ShowsAudiobooks(string server, string profileScope) => YesNo(Audiobooks(server, profileScope));

    public static void KeepShowsAudiobooks(string server, string profileScope, bool shows) =>
        Write(Audiobooks(server, profileScope), json => json.WriteBooleanValue(shows));

    /// <summary>The Sort and Filter kept for a library's Browse, the page's own JSON; null when there is none.</summary>
    public static string? LibraryFilter(StoredLibrary library) => Text(OfLibrary("library_filter", library));

    /// <summary>Null forgets it.</summary>
    public static void KeepLibraryFilter(StoredLibrary library, string? filter) =>
        Write(OfLibrary("library_filter", library), filter);

    /// <summary>Kept unless the viewer turned it off (BrowsePrefsStore.kt).</summary>
    public static bool IsLibraryFilterKept(StoredLibrary library) => YesNo(OfLibrary("library_filter_kept", library));

    public static void SetLibraryFilterKept(StoredLibrary library, bool kept) =>
        Write(OfLibrary("library_filter_kept", library), json => json.WriteBooleanValue(kept));

    /// <summary>The one session of the versions before the list of servers.</summary>
    internal static Connection.LegacyServerSession LegacySession
    {
        get
        {
            var stored = Read(new("legacy_session"));
            string? Field(string name) => stored.GetProperty(name).GetString();
            var expires = stored.GetProperty("access_token_expires");
            return new(Field("server_url"), Field("server_name"), Field("profile_id"), Field("profile_name"),
                Field("profile_avatar"), Field("account_name"),
                expires.ValueKind == JsonValueKind.Number ? DateTimeOffset.FromUnixTimeSeconds(expires.GetInt64()) : null);
        }
    }

    /// <summary>For <see cref="ISettingsMemory"/>.</summary>
    public static string? Remembered(string what, string viewer) => Text(OfViewer(what, viewer));

    public static void Remember(string what, string viewer, string value) => Write(OfViewer(what, viewer), value);

    /// <summary>A setting's name in calls.rs, and what says whose it is.</summary>
    private readonly record struct Setting(string Name, Action<Utf8JsonWriter>? Whose = null);

    private static Setting OfServer(string name, string server) => new(name, json => json.WriteString("server", server));

    private static Setting OfAccount(string scope) => new("playback_login", json => json.WriteString("account_scope", scope));

    private static Setting OfProfile(string scope) => new("profile_accent", json => json.WriteString("profile_scope", scope));

    private static Setting OfViewer(string what, string viewer) => new("remembered", json =>
    {
        json.WriteString("what", what);
        json.WriteString("viewer", viewer);
    });

    private static Setting Audiobooks(string server, string profileScope) => new("audiobooks", json =>
    {
        json.WriteString("server", server);
        json.WriteString("profile_scope", profileScope);
    });

    private static Setting OfLibrary(string name, StoredLibrary library) => new(name, json =>
    {
        json.WriteString("server", library.Server);
        json.WriteString("profile_scope", library.ProfileScope);
        json.WriteString("library", library.Library);
        json.WriteString("media_type", library.MediaType);
    });

    private static void WriteTab(Utf8JsonWriter json, string accountScope, string? profile, string tab)
    {
        json.WriteString("account_scope", accountScope);
        json.WriteString("profile", profile);
        json.WriteString("tab", tab);
    }

    private static string? Text(Setting setting) => Read(setting).GetString();

    private static bool YesNo(Setting setting) => Read(setting).GetBoolean();

    private static JsonElement Read(Setting setting) =>
        BaleCoreNative.Call("storage.read_setting", json => Write(json, setting), BaleCoreJson.Default.JsonElement);

    private static void Write(Setting setting, string? text) => Write(setting, json => json.WriteStringValue(text));

    private static void Write(Setting setting, Action<Utf8JsonWriter> value) =>
        BaleCoreNative.Call("storage.write_setting", json =>
        {
            Write(json, setting);
            json.WritePropertyName("value");
            value(json);
        }, BaleCoreJson.Default.JsonElement);

    private static void Write(Utf8JsonWriter json, Setting setting)
    {
        json.WriteString("setting", setting.Name);
        setting.Whose?.Invoke(json);
    }
}

/// <summary>A library whose Browse is kept.</summary>
/// <param name="Server">The server's address as <see cref="Uri.ToString"/> writes it.</param>
public sealed record StoredLibrary(string Server, string? ProfileScope, string Library, string? MediaType);
