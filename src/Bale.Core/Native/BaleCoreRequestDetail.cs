using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Requests;

namespace Bale.Core.Native;

internal sealed record RequestActionDto(int Kind, RequestCopyDto Label, string? Icon, bool On);

internal sealed record RequestDetailDto(bool Ended, RequestProgressDto? Progress, bool OpensLibrary, int PrimaryAction,
    RequestCopyDto PrimaryTitle, bool CanCancel, bool CanFollow, RequestActionDto[] Actions, RequestCopyDto[] RequestFacts,
    RequestCopyDto DetailsLine, RequestCopyDto LandingDetailsLine, string? Quality, string? Credit);

/// <summary>
/// Everything Request Detail's rules decide for one <see cref="RequestDetailState"/> (native/bale-core request_detail.rs,
/// docs/rust-port.md slice 22), from one call on first use.
/// </summary>
internal sealed class RequestDetailSnapshot
{
    // Beside the record, not in it: a field would join its value equality, and a `with` copy would inherit it.
    private static readonly ConditionalWeakTable<RequestDetailState, RequestDetailSnapshot> Cache = new();

    private readonly Inputs _inputs;
    private readonly (string? Quality, string? Status)[] _targets;

    public bool Ended { get; }
    public RequestProgress? Progress { get; }
    public bool OpensLibrary { get; }
    public RequestPrimaryAction PrimaryAction { get; }
    public string PrimaryTitle { get; }
    public bool CanCancel { get; }
    public bool CanFollow { get; }
    public IReadOnlyList<RequestAction> Actions { get; }
    public IReadOnlyList<string> RequestFacts { get; }
    public string DetailsLine { get; }
    public string LandingDetailsLine { get; }
    public string? Quality { get; }
    public string? Credit { get; }

    /// <summary>
    /// The instance's snapshot. The record is immutable but the server models it holds are not, so a snapshot is used
    /// only while every value the rules read is still the one it was computed from.
    /// </summary>
    public static RequestDetailSnapshot For(RequestDetailState state)
    {
        var inputs = Inputs.Of(state);
        if (Cache.TryGetValue(state, out var cached) && cached._inputs == inputs && cached.HasTargets(state.Record?.Targets))
            return cached;
        var snapshot = new RequestDetailSnapshot(inputs, state.Record?.Targets);
        Cache.AddOrUpdate(state, snapshot);
        return snapshot;
    }

    private RequestDetailSnapshot(Inputs inputs, List<RequestTarget>? targets)
    {
        _inputs = inputs;
        _targets = targets?.Select(target => (target.Quality, target.Status)).ToArray() ?? [];
        var result = BaleCoreNative.Call("requests.detail", Write, BaleCoreJson.Default.RequestDetailDto);
        Ended = result.Ended;
        Progress = result.Progress?.ToManaged();
        OpensLibrary = result.OpensLibrary;
        PrimaryAction = (RequestPrimaryAction)result.PrimaryAction;
        PrimaryTitle = result.PrimaryTitle.ToManaged();
        CanCancel = result.CanCancel;
        CanFollow = result.CanFollow;
        Actions = Array.ConvertAll(result.Actions, action =>
            new RequestAction((RequestActionKind)action.Kind, action.Label.ToManaged(), action.Icon, action.On));
        RequestFacts = Array.ConvertAll(result.RequestFacts, fact => fact.ToManaged());
        DetailsLine = result.DetailsLine.ToManaged();
        LandingDetailsLine = result.LandingDetailsLine.ToManaged();
        Quality = result.Quality;
        Credit = result.Credit;
    }

    private bool HasTargets(List<RequestTarget>? targets)
    {
        if ((targets?.Count ?? 0) != _targets.Length) return false;
        for (var i = 0; i < _targets.Length; i++)
        {
            if (_targets[i] != (targets![i].Quality, targets[i].Status)) return false;
        }
        return true;
    }

    private void Write(Utf8JsonWriter writer)
    {
        writer.Text("availability", _inputs.Availability);
        if (!_inputs.HasRequest) writer.WriteNull("request");
        else
        {
            writer.WriteStartObject("request");
            writer.Text("state", _inputs.RequestState);
            writer.Text("status", _inputs.RequestStatus);
            writer.Text("reason", _inputs.RequestReason);
            Flag(writer, "requestable", _inputs.Requestable);
            Flag(writer, "requested_by_viewer", _inputs.RequestedByViewer);
            writer.Text("request_id", _inputs.RequestId);
            Flag(writer, "following", _inputs.Following);
            writer.WriteEndObject();
        }
        writer.Text("library_content_id", _inputs.LibraryContentId);
        writer.Text("director", _inputs.Director);
        writer.WriteStartArray("creators");
        if (_inputs.Creators > 0) writer.WriteStringValue(_inputs.FirstCreator);
        if (_inputs.Creators > 1) writer.WriteStringValue(_inputs.SecondCreator);
        writer.WriteEndArray();
        if (!_inputs.HasRecord) writer.WriteNull("record");
        else
        {
            writer.WriteStartObject("record");
            writer.Text("id", _inputs.Id);
            writer.Text("state", _inputs.State);
            writer.Text("status", _inputs.Status);
            writer.Text("outcome", _inputs.Outcome);
            writer.Text("outcome_reason", _inputs.OutcomeReason);
            writer.Text("last_error", _inputs.LastError);
            writer.WriteStartArray("targets");
            foreach (var (quality, status) in _targets)
            {
                writer.WriteStartObject();
                writer.Text("quality", quality);
                writer.Text("status", status);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteEndObject();
        }
        writer.Text("requested_day", _inputs.RequestedDay);
        writer.WriteBoolean("follow_supported", _inputs.FollowSupported);
        writer.WriteBoolean("is_submitting", _inputs.IsSubmitting);
        writer.WriteBoolean("is_cancelling", _inputs.IsCancelling);
        writer.WriteBoolean("submission_unconfirmed", _inputs.SubmissionUnconfirmed);
        writer.WriteBoolean("cancel_unconfirmed", _inputs.CancelUnconfirmed);
    }

    private static void Flag(Utf8JsonWriter writer, string name, bool? value)
    {
        if (value is { } flag) writer.WriteBoolean(name, flag);
        else writer.WriteNull(name);
    }

    /// <summary>
    /// What the rules read, except the targets: both the call's argument and the cache's key. The culture is in it because
    /// it formats the day and capitalizes a server's reason.
    /// </summary>
    private readonly record struct Inputs(CultureInfo Culture, string? Availability, string? LibraryContentId, string? Director,
        int Creators, string? FirstCreator, string? SecondCreator, bool HasRequest, string? RequestState, string? RequestStatus,
        string? RequestReason, bool? Requestable, bool? RequestedByViewer, string? RequestId, bool? Following, bool HasRecord,
        string? Id, string? State, string? Status, string? Outcome, string? OutcomeReason, string? LastError, string? RequestedDay,
        bool FollowSupported, bool IsSubmitting, bool IsCancelling, bool SubmissionUnconfirmed, bool CancelUnconfirmed)
    {
        public static Inputs Of(RequestDetailState state)
        {
            var (detail, request, record) = (state.Detail, state.Detail.Request, state.Record);
            // The credit names the first two.
            var creators = Math.Min(detail.Creators?.Count ?? 0, 2);
            return new(CultureInfo.CurrentCulture, detail.Availability, detail.LibraryContentId, detail.Director, creators,
                creators > 0 ? detail.Creators![0] : null, creators > 1 ? detail.Creators![1] : null, request is not null,
                request?.State, request?.Status, request?.Reason, request?.Requestable, request?.RequestedByViewer,
                request?.RequestId, request?.Following, record is not null, record?.Id, record?.State, record?.Status,
                record?.Outcome, record?.OutcomeReason, record?.LastError, state.RequestedDay, state.FollowSupported,
                state.IsSubmitting, state.IsCancelling, state.SubmissionUnconfirmed, state.CancelUnconfirmed);
        }
    }
}
