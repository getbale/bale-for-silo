using System.Buffers;
using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>
/// What the host answers when the window that Rust draws in asks it something: what came of a call
/// (native/bale-app/src/navigation/host.rs's <c>Answer</c>), and what a new page starts with (target.rs's <c>Facts</c>).
/// How a page goes on screen is <see cref="AppPage.Attach"/>. The same samples hold both sides to it (AppWindowTests).
/// </summary>
public static class WindowAnswer
{
    /// <summary>There was nothing to do, or it went wrong.</summary>
    public static byte[] NotDone { get; } = Json(_ => { });

    /// <summary>For a call that only says whether something is so, too.</summary>
    public static byte[] Done(bool isDone = true) => isDone ? Json(json => json.WriteBoolean("is_done", true)) : NotDone;

    /// <summary>What the Calendar starts with.</summary>
    /// <param name="filter">The view that was kept: following, trending or all.</param>
    /// <param name="language">The viewer's.</param>
    public static byte[] CalendarFacts(string? filter, CultureInfo language) => Json(json =>
    {
        json.WriteString("filter", filter);
        json.WriteStartArray("languages");
        foreach (var name in BaleCoreCalendarLocale.Names(language)) json.WriteStringValue(name);
        json.WriteEndArray();
    });

    /// <summary>What a library's page starts with.</summary>
    /// <param name="filter">The kept choices, as the page gave them.</param>
    /// <param name="preserve">Whether the library keeps its choices.</param>
    public static byte[] LibraryFacts(string? filter, bool preserve) => Json(json =>
    {
        json.WriteString("filter", filter);
        json.WriteBoolean("preserve", preserve);
    });

    /// <summary>What a server gets to know of this Xbox (native/bale-app/src/host.rs's <c>SignInDevice</c>).</summary>
    public static byte[] Device(ClientIdentity device) => Json(json =>
    {
        json.WriteString("name", device.DeviceName);
        json.WriteString("platform", device.Platform);
        json.WriteStartArray("headers");
        foreach (var (name, value) in SiloRequestHeaders.All(device))
        {
            json.WriteStartArray();
            json.WriteStringValue(name);
            json.WriteStringValue(value);
            json.WriteEndArray();
        }
        json.WriteEndArray();
    });

    /// <summary>The network now (native/bale-core/src/connection_speed.rs's <c>Network</c>).</summary>
    /// <param name="transport">wifi, ethernet, cellular or other.</param>
    public static byte[] Network(bool isMetered, string transport) => Json(json =>
    {
        json.WriteBoolean("is_metered", isMetered);
        json.WriteString("transport", transport);
    });

    /// <summary>The day of a moment on the viewer's calendar.</summary>
    public static byte[] LocalDay(DateTimeOffset moment, TimeZoneInfo zone) => Json(json =>
    {
        var local = TimeZoneInfo.ConvertTime(moment, zone);
        json.WriteNumber("month", local.Month);
        json.WriteNumber("day", local.Day);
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
}
