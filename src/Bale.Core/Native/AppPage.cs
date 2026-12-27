using System.Buffers;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>
/// A page whose logic is Rust (native/bale-app; native/bale-native/src/app_abi): what it has read, and the place it was
/// left at. It lives as long as there is a way back to it, on screen or not. For the UI thread. Only on Windows, like the
/// pages.
/// </summary>
public sealed partial class AppPage : SafeHandle
{
    private const string Library = "bale_native";

    internal AppPage(ulong id) : base(0, ownsHandle: true) => SetHandle((nint)id);

    public ulong Id => (ulong)handle;

    public override bool IsInvalid => handle == 0;

    protected override bool ReleaseHandle()
    {
        bale_app_free((ulong)handle);
        return true;
    }

    /// <summary>What a grid page starts with (host.rs's <c>Start</c>).</summary>
    /// <param name="filter">A library's kept choices, as the page gave them.</param>
    /// <param name="preserve">Whether the library keeps its choices.</param>
    internal static byte[] GridStart(GridSource source, string? profile, string? filter, bool preserve) => Json(json =>
    {
        json.WriteString("page", "grid");
        json.WritePropertyName("source");
        json.WriteRawValue(source.Json);
        json.WriteString("viewer", profile ?? string.Empty);
        json.WriteString("filter", filter);
        json.WriteBoolean("preserve", preserve);
    });

    /// <summary>What a person's page starts with.</summary>
    internal static byte[] PersonStart(string personId) => Json(json =>
    {
        json.WriteString("page", "person");
        json.WriteString("person_id", personId);
    });

    internal static byte[] SearchStart() => Json(json => json.WriteString("page", "search"));

    /// <summary>What the Calendar starts with.</summary>
    /// <param name="filter">The view that was kept.</param>
    internal static byte[] CalendarStart(string? filter, CultureInfo language) => Json(json =>
    {
        json.WriteString("page", "calendar");
        json.WriteString("filter", filter);
        json.WriteStartArray("languages");
        foreach (var name in BaleCoreCalendarLocale.Names(language)) json.WriteStringValue(name);
        json.WriteEndArray();
    });

    /// <summary>What Home starts with.</summary>
    /// <param name="profile">Whose watch state it follows; null for a viewer without a profile.</param>
    internal static byte[] HomeStart(string? profile) =>
        LandingStart("home", json => json.WriteString("profile", profile is { Length: > 0 } ? profile : null));

    /// <summary>What a library's Recommended starts with.</summary>
    /// <param name="mediaScope">"movie" or "series" on a page of a mixed library that shows only those.</param>
    internal static byte[] RecommendedStart(string libraryId, string title, string? mediaScope) => LandingStart("library", json =>
    {
        json.WriteString("library_id", libraryId);
        json.WriteString("media_scope", mediaScope);
        json.WriteString("title", title);
    });

    internal static byte[] ForYouStart() => LandingStart("for_you");

    private static byte[] LandingStart(string feed, Action<Utf8JsonWriter>? write = null) => Json(json =>
    {
        json.WriteString("page", "landing");
        json.WriteString("feed", feed);
        write?.Invoke(json);
    });

    /// <summary>What the Requests page starts with.</summary>
    /// <param name="viewer">Whose requests: <see cref="Requests.RequestsFeed"/> counts the viewers.</param>
    /// <param name="sample">Built-in rows, of which nothing is sent (debug server).</param>
    internal static byte[] RequestsStart(long viewer, bool sample) => Json(json =>
    {
        json.WriteString("page", "requests");
        json.WriteNumber("viewer", viewer);
        json.WriteBoolean("sample", sample);
    });

    /// <summary>What the page of a title that can be requested starts with.</summary>
    /// <param name="viewer">As for <see cref="RequestsStart"/>.</param>
    /// <param name="type">"movie" or "series".</param>
    internal static byte[] RequestTitleStart(long viewer, string type, long tmdbId) => Json(json =>
    {
        json.WriteString("page", "request_title");
        json.WriteNumber("viewer", viewer);
        json.WriteString("type", type);
        json.WriteNumber("tmdb_id", tmdbId);
    });

    /// <summary>What the shell starts with, for the profile that is open.</summary>
    /// <param name="name">What its menu calls the viewer.</param>
    /// <param name="server">What the server is called.</param>
    /// <param name="picture">The profile's.</param>
    internal static byte[] ShellStart(string? profile, string name, string server, Uri? picture) => Json(json =>
    {
        json.WriteString("page", "shell");
        json.WriteString("profile", profile);
        json.WriteString("name", name);
        json.WriteString("server", server);
        json.WriteString("picture", picture?.AbsoluteUri);
    });

    /// <summary>How the page goes on screen (host.rs's <c>Attach</c>).</summary>
    /// <param name="current">False: it belongs to a viewer who has left, and shows nothing.</param>
    /// <param name="accentText">The ink of accent text, as ARGB.</param>
    /// <param name="accent">The viewer's accent for marks, as ARGB.</param>
    /// <param name="today">Where the viewer is.</param>
    /// <param name="isUnderShell">The shell's bar is over it.</param>
    /// <param name="viewer">For the shell: <see cref="SiloClient.RequestsViewer"/>.</param>
    /// <param name="time">For a page that shows times.</param>
    /// <param name="artwork">What is known of the settings a card's art follows, for a page that reads art itself.</param>
    /// <param name="playback">For a page that starts the player; <paramref name="tomorrow"/> as well.</param>
    /// <param name="tomorrow">When the day after <paramref name="today"/> begins, in Unix seconds.</param>
    /// <param name="lastViewer">For Who's watching.</param>
    /// <param name="xbox">For Settings.</param>
    /// <param name="saved">For a page about the servers and accounts on this Xbox.</param>
    /// <param name="canGoBack">There is a page behind it: for one that is the first of all at times.</param>
    /// <param name="signIn">For sign-in.</param>
    public static byte[] Attach(bool current, uint accentText, uint accent, NumberFormatInfo numbers, DateOnly today,
        bool isUnderShell = false, long viewer = 0, LocalTime? time = null, KnownArtwork? artwork = null,
        AppPlayback? playback = null, long? tomorrow = null, LastViewer? lastViewer = null, OnThisXbox? xbox = null,
        SavedServerState? saved = null, bool canGoBack = false, SignInAttach? signIn = null) => Json(json =>
    {
        json.WriteBoolean("current", current);
        WriteLook(json, accentText, accent);
        json.WriteStartObject("thousands");
        json.WriteString("separator", numbers.NumberGroupSeparator);
        json.WriteStartArray("sizes");
        foreach (var size in numbers.NumberGroupSizes) json.WriteNumberValue(size);
        json.WriteEndArray();
        json.WriteEndObject();
        json.WriteString("today", today.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture));
        json.WriteBoolean("is_under_shell", isUnderShell);
        json.WriteNumber("viewer", viewer);
        if (time is not null) WriteTime(json, time);
        if (artwork is not null) CalendarFeed.WriteSettings(json, "artwork", artwork.TitleArt, artwork.EpisodeImages);
        json.Number("tomorrow", tomorrow);
        if (playback is not null) WritePlayback(json, playback);
        if (lastViewer is not null) WriteLastViewer(json, lastViewer);
        if (xbox is not null) WriteOnThisXbox(json, xbox, TimeZoneInfo.Local);
        if (saved is not null) WriteSaved(json, saved);
        json.WriteBoolean("can_go_back", canGoBack);
        if (signIn is not null) WriteSignIn(json, signIn);
    });

    private static void WriteTime(Utf8JsonWriter json, LocalTime time)
    {
        json.WriteStartObject("local_time");
        json.WriteString("zone", time.Zone);
        CalendarFeed.WriteOffsets(json, time.Offsets);
        json.WriteStartObject("clock");
        json.WriteString("pattern", time.Pattern);
        json.WriteString("separator", time.Separator);
        json.WriteString("am", time.Am);
        json.WriteString("pm", time.Pm);
        json.WriteEndObject();
        json.WriteEndObject();
    }

    internal static void WriteLook(Utf8JsonWriter json, uint accentText, uint accent)
    {
        json.WriteNumber("accent_text", accentText);
        json.WriteNumber("accent", accent);
    }

    /// <summary>The accent is another one now.</summary>
    public void TellLook(uint accentText, uint accent) => Tell("look", json => WriteLook(json, accentText, accent));

    /// <summary>The day of a moment that the page asked for: the viewer's region and time zone are the console's to know.</summary>
    /// <param name="time">As the server wrote it.</param>
    public void TellDay(string time) => Tell("day", json => WriteDay(json, time, TimeZoneInfo.Local, CultureInfo.CurrentCulture));

    internal static void WriteDay(Utf8JsonWriter json, string time, TimeZoneInfo zone, CultureInfo culture)
    {
        json.WriteString("time", time);
        json.WriteString("day", Stamp(time) is { } moment ? TimeZoneInfo.ConvertTime(moment, zone).ToString("MMM d", culture) : null);
    }

    /// <summary>As the generated client read a time: DateTimeOffset.Parse would round a ninth digit up.</summary>
    private static DateTimeOffset? Stamp(string text)
    {
        var json = new Utf8JsonReader(JsonSerializer.SerializeToUtf8Bytes(text.Trim(), BaleCoreJson.Default.String));
        json.Read();
        return json.TryGetDateTimeOffset(out var stamp) ? stamp : null;
    }

    /// <summary>
    /// Tells the page what happened (host.rs's <c>Told</c>). It ignores what comes while it is not on screen, and logs what it
    /// doesn't know.
    /// </summary>
    /// <param name="write">Writes the event's members.</param>
    public unsafe void Tell(string what, Action<Utf8JsonWriter>? write = null)
    {
        var told = Told(what, write);
        fixed (byte* json = told) _ = bale_app_tell(Id, json, (nuint)told.Length);
    }

    internal static byte[] Told(string what, Action<Utf8JsonWriter>? write = null) => Json(json =>
    {
        json.WriteString("event", what);
        write?.Invoke(json);
    });

    private static byte[] Json(Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            write(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_app_free(ulong page);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_tell(ulong page, byte* json, nuint length);
}
