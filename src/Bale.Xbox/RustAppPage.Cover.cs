using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// What a page that has no top bar has around it: its own bar with the wordmark, and what stands in its place while it has
/// nothing to draw (host.rs's <c>Cover</c>): Bale's start screen, or what went wrong with a Retry.
/// </summary>
public sealed partial class RustAppPage
{
    private const string Tagline = "a client for Silo";

    private BackBar? _bar;
    // Made when first shown.
    private AppStartScreen? _startScreen;
    private Grid? _coverError;
    private TextBlock? _coverErrorText;
    private Button? _coverRetry;
    private RustSurface? _drawnError;

    private bool CoverErrorIsShown => _coverError?.Visibility == Visibility.Visible;

#if DEBUG_SERVER
    internal string DebugRustError => RustSurface.DebugLine("error", _drawnError, _coverErrorText?.Text ?? string.Empty)
        + RustSurface.DebugLine("error", _drawnNotice, _notice?.Text ?? string.Empty);
#endif

    /// <param name="hasBack">Whether it has Back from the start; else the page says when.</param>
    private void AddBar(bool hasBack)
    {
        _bar = new BackBar();
        Root.Children.Insert(Root.Children.IndexOf(Host), _bar);
        _bar.Attach(this, Tagline);
        _bar.ShowBack = hasBack;
    }

    private void SetCover(string cover, string? text = null)
    {
        ShowStartScreen(cover == "start");
        if (cover == "error") ShowCoverError(text ?? string.Empty);
        else HideCoverError();
    }

    private void ShowStartScreen(bool shown)
    {
        if (_startScreen is null)
        {
            if (!shown) return;
            _startScreen = new AppStartScreen();
            // Over the page and its bar, under what it asks.
            Root.Children.Insert(Root.Children.IndexOf(Warning) + 1, _startScreen);
        }
        _startScreen.Visibility = shown ? Visibility.Visible : Visibility.Collapsed;
    }

    private void ShowCoverError(string text)
    {
        if (_coverError is null)
        {
            var resources = Application.Current.Resources;
            _coverErrorText = new TextBlock { Style = (Style)resources["SkylineHomeStateTitleStyle"] };
            _coverRetry = new Button { Content = "Retry", Style = (Style)resources["SkylineHomeStateActionStyle"] };
            _coverRetry.Click += (_, _) => _entry?.Page.Tell("warning_retry");
            _coverRetry.PreviewKeyDown += OnCoverRetryKeyDown;
            _coverError = new Grid();
            LayoutV2.CentreError(_coverError, _coverErrorText, _coverRetry);
            Root.Children.Insert(Root.Children.IndexOf(Warning) + 1, _coverError);
        }
        _coverErrorText!.Text = text;
        _coverError.Visibility = Visibility.Visible;
        _drawnError ??= new RustSurface(_coverError, error: (_coverErrorText, _coverRetry!));
        _drawnError.Show();
        // Retry is all there is to focus (StatusViews.kt).
        FocusRetry.Until(_coverError, () => _wasLeft || !CoverErrorIsShown || FocusCoverRetry());
    }

    /// <summary>Focus on Retry while it is all there is; false otherwise.</summary>
    private bool FocusCoverRetry() => CoverErrorIsShown && _coverRetry!.Focus(FocusState.Programmatic);

    private void HideCoverError()
    {
        if (!CoverErrorIsShown) return;
        // Focus stays on the page when the button that has it goes.
        if (_coverRetry!.FocusState != FocusState.Unfocused) Host.Focus(FocusState.Programmatic);
        LeaveCoverError();
        _coverError!.Visibility = Visibility.Collapsed;
    }

    private void LeaveCoverError()
    {
        _drawnError?.Dispose();
        _drawnError = null;
    }

    /// <summary>There is nothing around Retry: every direction stays on it (StatusViews.kt).</summary>
    private static void OnCoverRetryKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (XamlFocusRouter.Direction(e.Key) is not null) e.Handled = true;
    }
}
