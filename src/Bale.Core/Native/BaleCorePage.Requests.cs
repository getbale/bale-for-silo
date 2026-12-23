using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Requests;

namespace Bale.Core.Native;

/// <summary>What the two pages of Requests answer: the list (native/bale-core/src/request_calls/requests_page.rs) and a title's (detail_page.rs).</summary>
internal sealed unsafe partial class BaleCorePage
{
    public RequestRowFacts[] RequestRows() => Ask("rows", "null"u8, BaleCoreJson.Default.RequestRowFactsArray)!;

    /// <summary>Where focus is in these rows when it was at <paramref name="before"/>.</summary>
    public RequestsFocus RequestsFocus(RequestsFocus before) => Ask("focus",
        JsonSerializer.SerializeToUtf8Bytes(before, BaleCoreJson.Default.RequestsFocus), BaleCoreJson.Default.RequestsFocus)!;

    /// <summary>What bale_ui_landing_set_rows reads, in Rust's own buffer: dispose it after use.</summary>
    public BaleCoreBuffer RequestsDrawing(RequestsFocus focus) =>
        Ask("draw", JsonSerializer.SerializeToUtf8Bytes(focus, BaleCoreJson.Default.RequestsFocus));

    /// <summary>What opening a card and holding Select on it need now, or null where there is none.</summary>
    public RequestCard? RequestCard(int row, int column) => Ask("card",
        JsonSerializer.SerializeToUtf8Bytes(new PagePosition(row, column), BaleCoreJson.Default.PagePosition), BaleCoreJson.Default.RequestCard);

    /// <summary>Whether a request is one of the cards.</summary>
    public bool ListsRequest(string id) =>
        Ask("lists", JsonSerializer.SerializeToUtf8Bytes(id, BaleCoreJson.Default.String), BaleCoreJson.Default.Boolean);

    /// <summary>What bale_ui_landing_set_hero reads of a card whose title was read, else null; in Rust's own buffer: dispose it after use.</summary>
    public BaleCoreBuffer RequestHero(string card) =>
        Ask("hero", JsonSerializer.SerializeToUtf8Bytes(card, BaleCoreJson.Default.String));

    /// <summary>A new list with the hero that <paramref name="title"/>, once read, has for a card.</summary>
    /// <param name="logo">Of the same title in the library.</param>
    public BaleCorePage WithRequestTitle(string card, BaleCorePage title, Uri? logo) =>
        Edit("title", title, JsonSerializer.SerializeToUtf8Bytes(new RequestHeroEdit(card, logo?.AbsoluteUri), BaleCoreJson.Default.RequestHeroEdit));

    /// <summary>The times whose days <see cref="RequestDrawOptions.Days"/> takes, as the server wrote them.</summary>
    public string[] RequestDates() => Ask("dates", "null"u8, BaleCoreJson.Default.StringArray)!;

    public RequestDrawing RequestDrawing(RequestDrawOptions options) => Ask("draw",
        JsonSerializer.SerializeToUtf8Bytes(options, BaleCoreJson.Default.RequestDrawOptions), BaleCoreJson.Default.RequestDrawing)!;

    /// <summary>What the call requests.create takes, or a JSON null while the title can't be requested.</summary>
    public JsonElement NewRequest() => Ask("create", "null"u8, BaleCoreJson.Default.JsonElement);

    /// <summary>The whole text behind the synopsis the hero shows; null without one.</summary>
    public SynopsisReaderContent? RequestReader() => Ask("reader", "null"u8, BaleCoreJson.Default.SynopsisReaderContent);

    /// <summary>A new page of the title with how it stands since the viewer's follow.</summary>
    /// <param name="answered">What the call requests.follow answered; a JSON null: it isn't followed any more.</param>
    public BaleCorePage WithFollow(JsonElement answered) =>
        Edit("request", null, JsonSerializer.SerializeToUtf8Bytes(answered, BaleCoreJson.Default.JsonElement));
}

/// <param name="Key">The card's.</param>
internal sealed record RequestHeroEdit(string Key, string? Logo);

/// <param name="Days">The day of each of the title's times, as the viewer's region writes it.</param>
/// <param name="Alert">Why the last action failed.</param>
internal sealed record RequestDrawOptions(IReadOnlyDictionary<string, string> Days, bool Submitting, bool Cancelling, string? Alert);
