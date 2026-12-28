using System.Buffers;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>
/// A page whose logic is Rust (native/bale-app; native/bale-native/src/app_abi), by its number: what the host tells it and takes
/// from it. Which pages there are is Rust's to know; what is said to one that is gone goes nowhere. For the UI thread. Only on
/// Windows, like the pages.
/// </summary>
public sealed partial class AppPage(ulong id)
{
    private const string Library = "bale_native";

    public ulong Id => id;

    /// <summary>
    /// How the page goes on screen (host.rs's <c>Attach</c>), but for what the way between the pages knows itself: whose page it is
    /// and what is around it.
    /// </summary>
    /// <param name="accentText">The ink of accent text, as ARGB.</param>
    /// <param name="accent">The viewer's accent for marks, as ARGB.</param>
    /// <param name="today">Where the viewer is.</param>
    /// <param name="viewer">For the shell: <see cref="SiloClient.RequestsViewer"/>.</param>
    /// <param name="time">For a page that shows times.</param>
    /// <param name="artwork">What is known of the settings a card's art follows, for a page that reads art itself.</param>
    /// <param name="playback">For a page that starts the player; <paramref name="tomorrow"/> as well.</param>
    /// <param name="tomorrow">When the day after <paramref name="today"/> begins, in Unix seconds.</param>
    /// <param name="lastViewer">For Who's watching.</param>
    /// <param name="xbox">For Settings.</param>
    /// <param name="saved">For a page about the servers and accounts on this Xbox.</param>
    /// <param name="signIn">For sign-in.</param>
    public static byte[] Attach(uint accentText, uint accent, NumberFormatInfo numbers, DateOnly today, long viewer = 0, LocalTime? time = null, KnownArtwork? artwork = null,
        AppPlayback? playback = null, long? tomorrow = null, LastViewer? lastViewer = null, OnThisXbox? xbox = null,
        SavedServerState? saved = null, SignInAttach? signIn = null) => Json(json =>
    {
        WriteLook(json, accentText, accent);
        json.WriteStartObject("thousands");
        json.WriteString("separator", numbers.NumberGroupSeparator);
        json.WriteStartArray("sizes");
        foreach (var size in numbers.NumberGroupSizes) json.WriteNumberValue(size);
        json.WriteEndArray();
        json.WriteEndObject();
        json.WriteString("today", today.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture));
        json.WriteNumber("viewer", viewer);
        if (time is not null) WriteTime(json, time);
        if (artwork is not null) CalendarFeed.WriteSettings(json, "artwork", artwork.TitleArt, artwork.EpisodeImages);
        json.Number("tomorrow", tomorrow);
        if (playback is not null) WritePlayback(json, playback);
        if (lastViewer is not null) WriteLastViewer(json, lastViewer);
        if (xbox is not null) WriteOnThisXbox(json, xbox, TimeZoneInfo.Local);
        if (saved is not null) WriteSaved(json, saved);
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
    private static extern unsafe int bale_app_tell(ulong page, byte* json, nuint length);
}
