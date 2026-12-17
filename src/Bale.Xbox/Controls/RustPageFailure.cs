using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// A Rust page whose visual failed to open (behavior-spec ST-6): the page shows the error state of ui-pages B.2 item 4
/// in plain XAML over its root, heading "This page couldn't open" and Retry (focused), which hides the state and
/// opens the Rust visual again in place. Back stays the page's. One instance per page, shared by every Rust page.
/// </summary>
internal sealed class RustPageFailure
{
    private readonly Panel _root;
    private readonly Control _page;
    private readonly Action _retry;
    private Grid? _panel;
    private Button? _button;

#if DEBUG_SERVER
    /// <summary>POST /rust-pages?fail=on: every Rust page open fails (as a real failure would), for this state.</summary>
    internal static bool FailOpens { get; set; }
#endif

    /// <param name="page">The page's focus owner: takes focus when the state goes while Retry has it, so focus never falls
    /// out of the page (to the shell's top bar) while the page reopens.</param>
    internal RustPageFailure(Panel root, Control page, Action retry)
    {
        _root = root;
        _page = page;
        _retry = retry;
    }

    internal bool IsShown => _panel is not null;

    /// <summary>
    /// <paramref name="open"/>'s page, or null when it failed (RustUi logs each failure once); in debug-server builds also
    /// null while <see cref="FailOpens"/> is on.
    /// </summary>
    internal static RustUi? Open(Func<RustUi?> open)
    {
#if DEBUG_SERVER
        if (FailOpens) return RustUi.ForcedOpenFailure("page open forced to fail by rust-pages?fail=on");
#endif
        return open();
    }

    /// <summary>Shows the error state over the page with Retry focused.</summary>
    internal void Show()
    {
        if (_panel is null)
        {
            var heading = new TextBlock { Text = PageOpenFailure.Heading };
            var button = new Button
            {
                Content = PageOpenFailure.RetryLabel,
                Style = (Style)Application.Current.Resources["SkylineHomeStateActionStyle"],
            };
            button.Click += OnRetry;
            button.Loaded += (_, _) =>
            {
                if (ReferenceEquals(button, _button)) button.Focus(FocusState.Programmatic);
            };
            var panel = new Grid();
            LayoutV2.CentreError(panel, heading, button);
            // Over everything the page lays out, whatever rows or columns its root has.
            Grid.SetRowSpan(panel, 100);
            Grid.SetColumnSpan(panel, 100);
            _panel = panel;
            _button = button;
            _root.Children.Add(panel);
        }
        Focus();
    }

    /// <summary>Focus on Retry while the state shows; false otherwise (the page restores its own focus).</summary>
    internal bool Focus() => _button is { } button && button.Focus(FocusState.Programmatic);

    internal void Hide()
    {
        if (_panel is null) return;
        if (_button is { } button)
        {
            button.Click -= OnRetry;
            if (button.FocusState != FocusState.Unfocused) _page.Focus(FocusState.Programmatic);
        }
        _root.Children.Remove(_panel);
        _panel = null;
        _button = null;
    }

    private void OnRetry(object sender, RoutedEventArgs e)
    {
        Hide();
        _retry();
    }
}
