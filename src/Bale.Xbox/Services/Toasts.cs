using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>Which icon a toast shows: `check` for something done, `info` otherwise.</summary>
internal enum ToastKind { Info, Done }

/// <summary>
/// The one toast (ui-components.md B.3 item 6), for the host's own pages: a short message that needs no answer, in the layer over
/// every page (<see cref="OverlayLayer"/>). It never replaces a failed action's caption line under its control (B.2 item 4). UI thread.
/// </summary>
internal static class Toasts
{
    /// <summary>Shows a toast (replacing the one showing) and returns its id for <see cref="IsShowing"/>.</summary>
    internal static long Show(string title, string? detail = null, ToastKind kind = ToastKind.Info) =>
        OverlayLayer.Ask(OverlayAsk.Toast(title, detail, isDone: kind == ToastKind.Done));

    /// <summary>Whether the toast <paramref name="id"/> from <see cref="Show"/> is still the one showing.</summary>
    internal static bool IsShowing(long id) => OverlayLayer.Ask(OverlayAsk.IsShowing(id)) == 1;

    /// <summary>Takes the toast <paramref name="id"/> away now if it is still the one showing.</summary>
    internal static void Hide(long id) => OverlayLayer.Ask(OverlayAsk.HideToast(id));
}
