using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Requests;

namespace Bale.Core.Native;

/// <summary>What a title's request page answers (native/bale-core/src/request_calls/detail_page.rs).</summary>
internal sealed unsafe partial class BaleCorePage
{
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

/// <param name="Days">The day of each of the title's times, as the viewer's region writes it.</param>
/// <param name="Alert">Why the last action failed.</param>
internal sealed record RequestDrawOptions(IReadOnlyDictionary<string, string> Days, bool Submitting, bool Cancelling, string? Alert);
