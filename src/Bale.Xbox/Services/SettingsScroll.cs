using Bale.Core.Layout;
using Bale.Core.Settings;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Scrolls a Settings list (the detail pane, a picker sheet) to its focused row as Android TV does
/// (<see cref="SettingsFocusScroll"/>). XAML brings a newly focused element into view only for keyboard focus, and then
/// just inside the edge; Settings moves focus itself, mostly with Focus(Programmatic), so each list reveals its row from
/// its focus handler, and <see cref="OwnBringIntoView"/> keeps XAML's reveal from moving the list a second time.
/// </summary>
internal static class SettingsScroll
{
    /// <summary>Stops XAML's bring-into-view at <paramref name="content"/>, the scroller's content, before the ScrollViewer sees it.</summary>
    public static void OwnBringIntoView(UIElement content) => content.BringIntoViewRequested += (_, args) => args.Handled = true;

    /// <summary>
    /// Scrolls <paramref name="scroller"/> so <paramref name="row"/>, inside its <paramref name="content"/>, settles at the
    /// pivot or stays at the current offset where possible. The focus ring must clear the list fade.
    /// False while the row isn't in the list or either isn't measured yet.
    /// </summary>
    public static bool Reveal(ScrollViewer scroller, UIElement content, FrameworkElement row, bool animate, bool pivot = true)
    {
        try
        {
            if (!SettingsInput.IsWithin(row, content)) return false;
            var top = row.TransformToVisual(content).TransformPoint(new Point(0, 0)).Y;
            var viewport = scroller.ViewportHeight;
            if (row.ActualHeight <= 0 || viewport <= 0) return false;
            var maxOffset = scroller.ScrollableHeight;
            var current = scroller.VerticalOffset;
            var preferred = pivot ? SettingsFocusScroll.Target(top, row.ActualHeight, viewport, maxOffset)!.Value : current;
            var ringTop = top - LayoutV2.Tokens.FocusReach;
            var ringBottom = top + row.ActualHeight + LayoutV2.Tokens.FocusReach;
            var fade = VerticalListFade.Measure(VerticalListFadeHost.RowPitch(scroller), viewport, current, maxOffset);
            var offset = fade.FocusOffset(preferred, ringTop, ringBottom, viewport, maxOffset);

            // The list glides to the new offset even when the row starts inside a fade band: rows move under the fixed mask
            // like cards under a row's edge fade, and the ring is clear of the band once the glide settles. Jumping here
            // made every scroll that a fade band triggers a snap (console 0.2.999, owner 12-08).
            // Always issued, even onto the current offset: a newer focus must retarget a glide still running.
            scroller.ChangeView(null, offset, null, disableAnimation: !animate);
            return true;
        }
        catch (Exception error)
        {
            Log.Error("Settings scroll", error);
            return false;
        }
    }
}
