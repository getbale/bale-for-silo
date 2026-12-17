using System.Globalization;
using Bale.Core.Api.Models;

namespace Bale.Core.Requests;

public enum RequestPrimaryAction { Request, Submitting, Status, OpenInLibrary }

/// <summary>A button of Request Detail's action row (ui-pages.md B.2 item 11).</summary>
public enum RequestActionKind { Request, Requesting, RequestAgain, OpenInLibrary, Status, Cancel, Follow }

/// <summary>One place of the action row: its kind, label, the status pill's icon (clock, download or info) and the
/// follow state (On: following, the button stops it).</summary>
public sealed record RequestAction(RequestActionKind Kind, string Label, string? Icon = null, bool On = false)
{
    /// <summary>The status pill is information: it takes no focus (PM-Req-1).</summary>
    public bool Focusable => Kind != RequestActionKind.Status;
}

/// <summary>shared RequestDetailViewModel.kt: stable primary action, own-record fallback and follow gating.</summary>
public sealed record RequestDetailState(RequestMediaDetail Detail, MediaRequest? Record, bool FollowSupported = false,
    bool IsSubmitting = false, bool IsCancelling = false, bool SubmissionUnconfirmed = false, bool CancelUnconfirmed = false)
{
    private RequestProgress? TitleProgress => RequestPresentation.Progress(Detail.Availability, Detail.Request);
    private RequestProgress? ActiveRecord => Record?.Outcome == "active" && RequestPresentation.Progress(Record) is
        { Display: RequestDisplay.Pending or RequestDisplay.OnTheWay } active ? active : null;
    private MediaRequest? CurrentOwnRecord => Record is not { } own ? null
        : own.Outcome == "active" ? own
        : TitleProgress?.Display == RequestDisplay.InLibrary || Detail.Request?.RequestId is { } id && id != own.Id ? null : own;
    public MediaRequest? EndedRequest => CurrentOwnRecord is { } own && RequestPresentation.Progress(own).Display is
        RequestDisplay.Declined or RequestDisplay.Failed ? own : null;

    public RequestProgress? Progress => CurrentOwnRecord is { } own && (ActiveRecord is not null || EndedRequest is not null
        || Detail.Request?.RequestId == own.Id) ? RequestPresentation.Progress(own)
        : TitleProgress is { Display: not RequestDisplay.Unavailable } progress ? progress : null;
    public bool ShowsStatus => Progress is { Display: not RequestDisplay.InLibrary };
    public string? LibraryItemToOpen => TitleProgress?.LibraryItemToOpen(Detail.LibraryContentId);
    public RequestPrimaryAction PrimaryAction => LibraryItemToOpen is not null ? RequestPrimaryAction.OpenInLibrary
        : IsSubmitting ? RequestPrimaryAction.Submitting
        : SubmissionUnconfirmed ? RequestPrimaryAction.Status
        : TitleProgress is { } state && !(state.Display is RequestDisplay.Declined or RequestDisplay.Failed && Detail.Request?.Requestable == true)
            || ActiveRecord is not null ? RequestPrimaryAction.Status : RequestPrimaryAction.Request;

    public string PrimaryTitle => PrimaryAction switch
    {
        RequestPrimaryAction.OpenInLibrary => "Open in Library",
        RequestPrimaryAction.Submitting => "Requesting…",
        RequestPrimaryAction.Request => EndedRequest is null ? "Request" : "Request Again",
        _ when SubmissionUnconfirmed => "Not confirmed yet",
        _ => (Progress ?? TitleProgress)?.DetailTitle ?? "Unavailable",
    };
    public bool CanCancel => !IsCancelling && !CancelUnconfirmed && Record is { Id.Length: > 0 }
        && RequestPresentation.Progress(Record).Display == RequestDisplay.Pending;
    public bool CanFollow => FollowSupported && Detail.Request is
        { Requestable: not true, RequestedByViewer: not true, Reason: "already_requested" }
        && TitleProgress is { Display: not (RequestDisplay.InLibrary or RequestDisplay.Unavailable) };
    public bool IsFollowing => Detail.Request?.Following == true;
    public string FollowTitle => IsFollowing ? "Stop notifying me" : "Notify me when available";
    /// <summary>
    /// The action row (ui-pages.md B.2 item 11): the first place (Request, Requesting…, Request Again, Open in Library, or
    /// the status pill), then Cancel request or Notify me when either applies. An action in flight leaves the row as
    /// it was (PM-Req-3): Cancel stays while it cancels.
    /// </summary>
    public IReadOnlyList<RequestAction> Actions
    {
        get
        {
            var actions = new List<RequestAction>(2);
            actions.Add(PrimaryAction switch
            {
                RequestPrimaryAction.OpenInLibrary => new(RequestActionKind.OpenInLibrary, PrimaryTitle),
                RequestPrimaryAction.Submitting => new(RequestActionKind.Requesting, PrimaryTitle),
                RequestPrimaryAction.Request => new(EndedRequest is null ? RequestActionKind.Request : RequestActionKind.RequestAgain,
                    PrimaryTitle),
                _ => new(RequestActionKind.Status, PrimaryTitle, StatusIcon),
            });
            if ((this with { IsCancelling = false }).CanCancel) actions.Add(new(RequestActionKind.Cancel, "Cancel request"));
            else if (CanFollow) actions.Add(new(RequestActionKind.Follow, FollowTitle, On: IsFollowing));
            return actions;
        }
    }

    /// <summary>The status pill's icon: clock while pending or not confirmed, download on the way, else info.</summary>
    private string StatusIcon => SubmissionUnconfirmed ? "clock" : (Progress ?? TitleProgress)?.Display switch
    {
        RequestDisplay.Pending => "clock",
        RequestDisplay.OnTheWay => "download",
        _ => "info",
    };

    /// <summary>
    /// The details line's parts after the credit (ui-pages.md B.2 item 11): an own request "Requested &lt;day&gt;" and
    /// its quality summary; someone else's "Requested by another member"; an ended request its status and reason.
    /// </summary>
    public IReadOnlyList<string> RequestFacts
    {
        get
        {
            if (EndedRequest is not null && Progress is { } ended) return [ended.DetailTitle];
            if (CurrentOwnRecord is not null && ActiveRecord is not null)
            {
                var facts = new List<string>(2) { RequestedDay is { } day ? $"Requested {day}" : "Requested" };
                if (Quality is { } quality) facts.Add(quality);
                return facts;
            }
            if (TitleProgress is { Display: RequestDisplay.Declined or RequestDisplay.Failed } title) return [title.DetailTitle];
            if (Detail.Request is { RequestedByViewer: not true, Reason: "already_requested" }
                && TitleProgress is { Display: RequestDisplay.Pending or RequestDisplay.OnTheWay })
                return ["Requested by another member"];
            return [];
        }
    }

    /// <summary>The whole details line: the credit, then <see cref="RequestFacts"/>, joined by the details dot.</summary>
    public string DetailsLine => string.Join(" · ", new[] { Credit }.Concat(RequestFacts).Where(part => !string.IsNullOrEmpty(part)));

    /// <summary>The Requests landing details line includes the status that Detail shows on its action pill.</summary>
    public string LandingDetailsLine()
    {
        IReadOnlyList<string> facts = Progress switch
        {
            { Display: RequestDisplay.InLibrary } available => [available.DetailTitle],
            _ when CurrentOwnRecord is not null && ActiveRecord is { } active => [active.DetailTitle, Quality ?? string.Empty],
            _ => RequestFacts,
        };
        return string.Join(" · ", facts.Prepend(Credit).Where(part => !string.IsNullOrEmpty(part)));
    }

    public IReadOnlyList<RequestTitle> Recommendations => (Detail.Recommendations ?? [])
        .Where(result => RequestPresentation.CanRequest(result.MediaType)).Select(RequestPresentation.Title).ToArray();
    public string? RequestedDay => RequestPresentation.Day(Record?.CreatedAt);
    public string? Quality => RequestPresentation.QualitySummary(Record?.Targets);
    public string? Credit => !string.IsNullOrWhiteSpace(Detail.Director) ? $"Directed by {Detail.Director}"
        : Detail.Creators is { Count: > 0 } creators ? $"Created by {string.Join(", ", creators.Take(2))}" : null;
    public string Facts => string.Join(" · ", new[]
    {
        Detail.Year is > 0 ? Detail.Year.Value.ToString(CultureInfo.CurrentCulture) : null,
        Detail.MediaType == "series" ? Detail.NumberOfSeasons is > 0
            ? $"{Detail.NumberOfSeasons} {(Detail.NumberOfSeasons == 1 ? "season" : "seasons")}" : null
            : Detail.Runtime is > 0 ? Detail.Runtime >= 60 ? $"{Detail.Runtime / 60}h {Detail.Runtime % 60}m" : $"{Detail.Runtime}m" : null,
        Detail.VoteAverage is > 0 ? $"TMDB {Detail.VoteAverage.Value.ToString("0.0", CultureInfo.CurrentCulture)}" : null,
    }.Where(value => value is not null));
}
