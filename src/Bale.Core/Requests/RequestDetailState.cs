using Bale.Core.Api.Models;
using Bale.Core.Native;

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

/// <summary>
/// shared RequestDetailViewModel.kt: stable primary action, own-record fallback and follow gating. The decisions are Rust
/// (native/bale-core request_detail.rs, docs/rust-port.md slice 22), read from one cached snapshot per instance.
/// </summary>
public sealed record RequestDetailState(RequestMediaDetail Detail, MediaRequest? Record, bool FollowSupported = false,
    bool IsSubmitting = false, bool IsCancelling = false, bool SubmissionUnconfirmed = false, bool CancelUnconfirmed = false)
{
    private RequestDetailSnapshot Snapshot => RequestDetailSnapshot.For(this);

    public MediaRequest? EndedRequest => Snapshot.Ended ? Record : null;
    public RequestProgress? Progress => Snapshot.Progress;
    public string? LibraryItemToOpen => Snapshot.OpensLibrary ? Detail.LibraryContentId : null;
    public RequestPrimaryAction PrimaryAction => Snapshot.PrimaryAction;
    public string PrimaryTitle => Snapshot.PrimaryTitle;
    public bool CanCancel => Snapshot.CanCancel;
    public bool CanFollow => Snapshot.CanFollow;
    public bool IsFollowing => Detail.Request?.Following == true;

    /// <summary>
    /// The action row (ui-pages.md B.2 item 11): the first place (Request, Requesting…, Request Again, Open in Library, or
    /// the status pill), then Cancel request or Notify me when either applies. An action in flight leaves the row as
    /// it was (PM-Req-3): Cancel stays while it cancels.
    /// </summary>
    public IReadOnlyList<RequestAction> Actions => Snapshot.Actions;

    /// <summary>
    /// The details line's parts after the credit (ui-pages.md B.2 item 11): an own request "Requested &lt;day&gt;" and
    /// its quality summary; someone else's "Requested by another member"; an ended request its status and reason.
    /// </summary>
    public IReadOnlyList<string> RequestFacts => Snapshot.RequestFacts;

    /// <summary>The whole details line: the credit, then <see cref="RequestFacts"/>, joined by the details dot.</summary>
    public string DetailsLine => Snapshot.DetailsLine;

    /// <summary>The Requests landing details line includes the status that Detail shows on its action pill.</summary>
    public string LandingDetailsLine() => Snapshot.LandingDetailsLine;

    public IReadOnlyList<RequestTitle> Recommendations => BaleCoreRequests.Recommendations(Detail.Recommendations);
    public string? RequestedDay => RequestPresentation.Day(Record?.CreatedAt);
    public string? Quality => Snapshot.Quality;
    public string? Credit => Snapshot.Credit;
}
