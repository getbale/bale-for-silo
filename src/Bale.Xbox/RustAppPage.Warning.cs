using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// What a page says under its rows (host.rs's <c>Warning</c>), such as a library whose rows could not all be read, and its
/// Retry: Down goes there from where the page says, Up and Back return to the rows (TvLibraryDetailScreen.kt.RecommendedTab).
/// </summary>
public sealed partial class RustAppPage
{
    private bool _reachesWarning;

    private void InitWarning()
    {
        WarningRetry.Click += (_, _) =>
        {
            // Focus goes back to the rows before the button is gone.
            RestoreFocus();
            ShowWarning(null, canReach: false);
            _entry?.Page.Tell("warning_retry");
        };
        Warning.PreviewKeyDown += OnWarningKeyDown;
    }

    private void ShowWarning(string? text, bool canReach)
    {
        _reachesWarning = text is not null && canReach;
        WarningText.Text = text ?? string.Empty;
        Warning.Visibility = text is null ? Visibility.Collapsed : Visibility.Visible;
    }

    /// <summary>Host's Down onto Retry; true when it was that.</summary>
    private bool EnterWarning(KeyRoutedEventArgs e)
    {
        if (!_reachesWarning || e.OriginalKey is not (VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown)) return false;
        e.Handled = true;
        WarningRetry.Focus(FocusState.Keyboard);
        return true;
    }

    /// <summary>Back on Retry returns to the rows, as Up does.</summary>
    private bool LeaveWarning()
    {
        if (WarningRetry.FocusState == FocusState.Unfocused) return false;
        RestoreFocus();
        return true;
    }

    private void OnWarningKeyDown(object sender, KeyRoutedEventArgs e)
    {
        switch (e.OriginalKey)
        {
            case VirtualKey.Up:
            case VirtualKey.GamepadDPadUp:
            case VirtualKey.GamepadLeftThumbstickUp:
                e.Handled = true;
                RestoreFocus();
                break;
            case VirtualKey.Down:
            case VirtualKey.Left:
            case VirtualKey.Right:
            case VirtualKey.GamepadDPadDown:
            case VirtualKey.GamepadDPadLeft:
            case VirtualKey.GamepadDPadRight:
            case VirtualKey.GamepadLeftThumbstickDown:
            case VirtualKey.GamepadLeftThumbstickLeft:
            case VirtualKey.GamepadLeftThumbstickRight:
                e.Handled = true;
                break;
        }
    }
}
