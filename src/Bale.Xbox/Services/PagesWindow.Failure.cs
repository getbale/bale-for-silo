using Bale.Core.Browse;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Nothing of Rust can be drawn, such as with a DLL that doesn't fit (behavior-spec ST-6): the window says so itself in plain XAML, as
/// ui-pages B.2 item 4 has it, with a Retry that has the focus. Back still goes back. A page that only can't be drawn itself is
/// Rust's to tell.
/// </summary>
internal static partial class PagesWindow
{
    private const ulong NoPage = 0;

    /// <summary>What says so, while it shows.</summary>
    private static Grid? _failure;
    /// <summary>The pages it is about.</summary>
    private static readonly HashSet<ulong> Undrawn = [];

    private static void CannotDraw(ulong? page)
    {
        Undrawn.Add(page ?? NoPage);
        ShowFailure();
    }

    /// <summary>This page left the screen, or it is about to open again.</summary>
    private static void IsNotUndrawn(ulong page)
    {
        Undrawn.Remove(NoPage);
        Undrawn.Remove(page);
        if (Undrawn.Count == 0) HideFailure();
    }

    private static void ShowFailure()
    {
        if (_failure is not null) return;
        var heading = new TextBlock { Text = PageOpenFailure.Heading, FontFamily = LayoutV2.Inter };
        var retry = new Button
        {
            Content = PageOpenFailure.RetryLabel,
            FontFamily = LayoutV2.Inter,
            // Not a C# cast: nothing else names this class, and what the resources give then comes as a plain object.
            Style = WinRT.CastExtensions.As<Style>(Application.Current.Resources["SkylineHomeStateActionStyle"]),
        };
        retry.Click += (_, _) => OpenAgain();
        var panel = _failure = new Grid();
        retry.Loaded += (_, _) =>
        {
            if (ReferenceEquals(panel, _failure)) retry.Focus(FocusState.Programmatic);
        };
        LayoutV2.CentreError(panel, heading, retry);
        Put(panel, FailureLayer);
    }

    private static void HideFailure()
    {
        if (_failure is not { } panel) return;
        _failure = null;
        // Before the button goes: XAML would look for another element.
        if (IsWithin(Windows.UI.Xaml.Input.FocusManager.GetFocusedElement() as DependencyObject, panel)) TakeFocus();
        _root!.Children.Remove(panel);
    }

    private static void OpenAgain()
    {
        Undrawn.Clear();
        HideFailure();
        if (_isOpen) bale_app_window_open_again();
        else OpenFirst();
    }
}
