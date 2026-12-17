namespace Bale.Core.Browse;

/// <summary>
/// The error state a page shows when its drawing layer fails to open (behavior-spec ST-6; ui-pages B.2 item 4): the
/// message as the heading, no hint, and Retry, which opens the page again.
/// </summary>
public static class PageOpenFailure
{
    public const string Heading = "This page couldn't open";
    public const string RetryLabel = HomeFeedback.RetryLabel;
}
