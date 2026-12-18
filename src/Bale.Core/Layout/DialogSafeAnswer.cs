namespace Bale.Core.Layout;

/// <summary>Which family a dialog belongs to, for its safe answer (behavior-spec ST-6a).</summary>
public enum DialogKind
{
    /// <summary>Sign out, connection consent, delete profile, remove server, remember account, reset, request actions.</summary>
    Confirmation,
    /// <summary>Leave Bale?</summary>
    Leave,
    /// <summary>The About link dialog with its QR code.</summary>
    Link,
    /// <summary>The synopsis, biography and request readers.</summary>
    Reader,
    /// <summary>The PIN pad.</summary>
    Pin,
}

/// <summary>
/// behavior-spec ST-6a (decision #43): a dialog whose drawing fails to open counts as answered at once with the answer
/// Back gives it, and Back is always the safe choice (it never confirms, signs out, deletes or leaves). A toast says so.
/// </summary>
public static class DialogSafeAnswer
{
    /// <summary>The toast shown where toasts can (ST-6a).</summary>
    public const string CouldNotOpen = "This couldn't open";

    /// <summary>What Back answers for a dialog of <paramref name="kind"/>; the label of the button it stands for.</summary>
    public static string For(DialogKind kind) => kind switch
    {
        DialogKind.Leave => "Stay",
        DialogKind.Link => "Done",
        DialogKind.Reader => "Close",
        DialogKind.Pin => "Close",
        _ => "Cancel",
    };
}
