using System.Buffers;
using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Native;

/// <summary>
/// What the host answers when the window that Rust draws in asks it something: what came of a call
/// (native/bale-app/src/navigation/host.rs's <c>Answer</c>), and what a new page starts with (target.rs's <c>Facts</c>).
/// How a page goes on screen is <see cref="AppPage.Attach"/>. The same samples hold both sides to it (AppWindowTests).
/// </summary>
public static class WindowAnswer
{
    /// <summary>There was nothing to do.</summary>
    public static byte[] NotDone { get; } = Json(_ => { });

    /// <summary>It went wrong, which is something else.</summary>
    public static byte[] Failed { get; } = Json(json => json.WriteBoolean("has_failed", true));

    /// <summary>For a call that only says whether something is so, too.</summary>
    public static byte[] Done(bool isDone = true) => isDone ? Json(json => json.WriteBoolean("is_done", true)) : NotDone;

    /// <param name="page">Which page the saved servers and accounts lead to: change_account, address, login or account.</param>
    public static byte[] Opens(string page) => Json(json =>
    {
        json.WriteBoolean("is_done", true);
        json.WriteString("opens", page);
    });

    /// <param name="id">Null: there is none.</param>
    public static byte[] Profile(string? id) => id is null ? NotDone : Json(json =>
    {
        json.WriteBoolean("is_done", true);
        json.WriteString("profile", id);
    });

    /// <summary>A server is gone.</summary>
    /// <param name="wasOpen">It was the one that is open.</param>
    public static byte[] Removed(bool wasOpen) => Json(json =>
    {
        json.WriteBoolean("is_done", true);
        if (wasOpen) json.WriteBoolean("was_open", true);
    });

    /// <summary>What the shell starts with.</summary>
    /// <param name="name">What its menu calls the viewer.</param>
    /// <param name="server">What the server is called.</param>
    /// <param name="picture">The profile's.</param>
    public static byte[] ShellFacts(string name, string server, Uri? picture) => Json(json =>
    {
        json.WriteString("name", name);
        json.WriteString("server", server);
        json.WriteString("picture", picture?.AbsoluteUri);
    });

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

    /// <summary>What the Requests pages start with.</summary>
    /// <param name="viewer"><see cref="SiloClient.RequestsViewer"/>.</param>
    public static byte[] RequestsFacts(long viewer) => Json(json => json.WriteNumber("requests_viewer", viewer));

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
