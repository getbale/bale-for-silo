#if DEBUG_SERVER
using Bale.Core;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Xbox;

/// <summary>A title's page for the debug server: its `open` and `play`, and where an opening spends its time.</summary>
public sealed partial class RustAppPage
{
    /// <summary>Only for a title's page.</summary>
    internal DebugTitleNavigation DebugTitle
    {
        get
        {
            var entry = _entry!;
            return new(entry.Client, entry.Title!.LibraryId, () => _rust is not null && CanOpen(entry) ? RustUi.DescribeApp(entry.Page) : string.Empty,
                entry.Page.Tell, () => _rust?.FocusAction(0));
        }
    }

    /// <summary>The navlog line's parameters for a title's page.</summary>
    internal static string DebugHistoryParameters(RustAppEntry entry, RustTitleEntry title)
    {
        // The page is made when it is first shown.
        var state = DebugTitleState.Read(entry.Made is { } page ? RustUi.DescribeApp(page) : string.Empty);
        return $"content={DebugNavigationHistory.Identity(state.Content ?? title.ContentId)}"
            + $" episode={DebugNavigationHistory.Identity(state.Episode ?? title.Episode ?? "none")}"
            + (title.LibraryId is { } library ? $" library={DebugNavigationHistory.Identity(library)}" : string.Empty);
    }

    /// <summary>The DetailOpen breakdown's wait for the title: the read that the page asks for next, which DetailFeed keeps.</summary>
    private static async Task DebugTimeReadAsync(SiloClient client, RustTitleEntry title)
    {
        var timing = DebugDetailOpenTiming.Shared;
        timing.At("loadStart");
        if (!timing.IsActive) return;
        var read = client.Detail.GetAsync(title.ContentId, title.LibraryId);
        timing.MarkDataStart(preloaded: read.IsCompleted);
        try
        {
            await read;
        }
        catch (Exception)
        {
            // The page shows it.
            return;
        }
        timing.MarkDataReady();
    }
}
#endif
