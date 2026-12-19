using System.Globalization;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Requests;

namespace Bale.Core.Native;

/// <summary>Text whose UTF-16 units at <paramref name="Capitals"/> still need the current culture's upper case.</summary>
internal sealed record RequestCopyDto(string Text, int[] Capitals)
{
    public string ToManaged() => Capitals.Length == 0 ? Text : string.Create(Text.Length, this, static (line, copy) =>
    {
        copy.Text.CopyTo(line);
        foreach (var at in copy.Capitals) line[at] = char.ToUpper(line[at], CultureInfo.CurrentCulture);
    });
}

internal sealed record RequestProgressDto(int Display, int CompletedSteps, int? CurrentStep, string ShortLabel,
    RequestCopyDto LongLabel, string? Reason)
{
    public RequestProgress ToManaged() =>
        new((RequestDisplay)Display, CompletedSteps, CurrentStep, ShortLabel, LongLabel.ToManaged(), Reason);
}

/// <summary>A card by its place in the list sent: a discover section's result, or an own request (no section).</summary>
internal sealed record RequestRowItemDto(int? Section, int Index, RequestProgressDto? Progress);

internal sealed record RequestRowDto(string Key, string Title, string? Eyebrow, RequestRowItemDto[] Items);

/// <summary>Request rules in native/bale-core (request_presentation.rs, request_rows.rs; docs/rust-port.md slice 22).</summary>
internal static class BaleCoreRequests
{
    public static RequestProgress Progress(string? state, string? status, string? outcome, string? reason) =>
        BaleCoreNative.Call("requests.progress", writer =>
        {
            writer.Text("state", state);
            writer.Text("status", status);
            writer.Text("outcome", outcome);
            writer.Text("reason", reason);
        }, BaleCoreJson.Default.RequestProgressDto).ToManaged();

    public static RequestProgress Progress(MediaRequest record) => BaleCoreNative.Call("requests.record_progress",
        writer => writer.Server("record", Decisive(record)), BaleCoreJson.Default.RequestProgressDto).ToManaged();

    public static RequestProgress? Progress(string? availability, RequestMediaState? request)
    {
        // A JSON null result: the title can be requested.
        RequestProgressDto? progress = BaleCoreNative.Call("requests.title_progress", writer =>
        {
            writer.Text("availability", availability);
            writer.Server("request", Decisive(request));
        }, BaleCoreJson.Default.RequestProgressDto);
        return progress?.ToManaged();
    }

    public static string DetailTitle(RequestProgress progress) => BaleCoreNative.Call("requests.detail_title", writer =>
    {
        writer.WriteNumber("display", (int)progress.Display);
        writer.Text("long_label", progress.LongLabel);
        writer.Text("reason", progress.Reason);
    }, BaleCoreJson.Default.RequestCopyDto).ToManaged();

    public static bool IsRemovableFailure(MediaRequest record) => BaleCoreNative.Call("requests.is_removable_failure",
        writer => writer.Server("record", Decisive(record)), BaleCoreJson.Default.Boolean);

    public static bool Supports(string? type) =>
        BaleCoreNative.Call("requests.supports", writer => writer.Text("input", type), BaleCoreJson.Default.Boolean);

    public static bool CanRequest(string? type) =>
        BaleCoreNative.Call("requests.can_request", writer => writer.Text("input", type), BaleCoreJson.Default.Boolean);

    public static string MediaTypeLabel(string type) =>
        BaleCoreNative.Call("requests.media_type_label", writer => writer.Text("input", type), BaleCoreJson.Default.String);

    public static string? ReasonCopy(string? token)
    {
        RequestCopyDto? copy = BaleCoreNative.Call("requests.reason_copy", writer => writer.Text("input", token),
            BaleCoreJson.Default.RequestCopyDto);
        return copy?.ToManaged();
    }

    public static string? QualitySummary(IEnumerable<RequestTarget>? targets) => BaleCoreNative.Call("requests.quality_summary",
        writer => writer.Server("targets", (targets ?? []).Select(Decisive)), BaleCoreJson.Default.String);

    /// <summary>The whole Requests page in one call; Rust answers with places in the two lists.</summary>
    public static IReadOnlyList<RequestRow> Rows(MediaRequest[] mine, DiscoverSectionCollection discover)
    {
        var rows = BaleCoreNative.Call("requests.rows", writer =>
        {
            writer.Server("mine", mine.Select(Decisive));
            writer.WriteStartArray("created");
            foreach (var record in mine)
            {
                if (record.CreatedAt is { } created) writer.WriteNumberValue(created.UtcTicks);
                else writer.WriteNullValue();
            }
            writer.WriteEndArray();
            writer.Server("discover", Decisive(discover));
        }, BaleCoreJson.Default.RequestRowDtoArray);
        return rows.Select(row => new RequestRow(row.Key, row.Title, row.Items.Select(Item).ToArray(), row.Eyebrow)).ToList();

        RequestTitle Item(RequestRowItemDto item) => item.Section is { } section
            ? RequestPresentation.Title(discover.Items![section].Results![item.Index], item.Progress?.ToManaged())
            : RequestPresentation.Title(mine[item.Index], item.Progress?.ToManaged());
    }

    public static IReadOnlyList<RequestTitle> Recommendations(List<RequestMediaResult>? results)
    {
        if (results is not { Count: > 0 }) return Array.Empty<RequestTitle>();
        return BaleCoreNative.Call("requests.recommendations", writer => writer.Server("results", results.Select(Decisive)),
                BaleCoreJson.Default.RequestRowItemDtoArray)
            .Select(item => RequestPresentation.Title(results[item.Index], item.Progress?.ToManaged())).ToArray();
    }

    // The server's models cross as the server's JSON, reduced to the fields the rules read: a discover page's overviews
    // and artwork paths would be most of the text.
    private static MediaRequest Decisive(MediaRequest record) => new()
    {
        MediaType = record.MediaType, State = record.State, Status = record.Status, Outcome = record.Outcome,
        OutcomeReason = record.OutcomeReason, LastError = record.LastError,
        Targets = record.Targets?.Select(Decisive).ToList(),
    };

    private static RequestTarget Decisive(RequestTarget target) => new() { Quality = target.Quality, Status = target.Status };

    private static RequestMediaState? Decisive(RequestMediaState? request) => request is null ? null : new()
    {
        State = request.State, Status = request.Status, Reason = request.Reason, Requestable = request.Requestable,
    };

    private static RequestMediaResult Decisive(RequestMediaResult result) => new()
    {
        MediaType = result.MediaType, TmdbId = result.TmdbId, Availability = result.Availability, Request = Decisive(result.Request),
    };

    private static DiscoverSectionCollection Decisive(DiscoverSectionCollection discover) => new()
    {
        Items = discover.Items?.Select(section => new DiscoverSection
        {
            Key = section.Key, Title = section.Title, Results = section.Results?.Select(Decisive).ToList(),
        }).ToList(),
        RowOrder = discover.RowOrder?.Select(row => new DiscoverRowRef { Key = row.Key, Type = row.Type }).ToList(),
    };
}
