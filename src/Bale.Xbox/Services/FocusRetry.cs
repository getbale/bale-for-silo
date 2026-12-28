using Windows.UI.Xaml;

namespace Bale.Xbox.Services;

/// <summary>
/// Keeps trying a focus move on each layout pass until it succeeds: the player's elements are there before they can take
/// focus, so a single Focus() call returns false and Windows' own first-focus pick wins.
/// </summary>
internal static class FocusRetry
{
    public static void Until(FrameworkElement layoutSource, Func<bool> tryFocus, int attempts = 60)
    {
        if (!tryFocus()) _ = new PendingMove(layoutSource, tryFocus, attempts);
    }

    /// <summary>Lives as long as it listens to the element's events.</summary>
    private sealed class PendingMove
    {
        private readonly FrameworkElement _source;
        private readonly Func<bool> _tryFocus;
        private int _left;

        public PendingMove(FrameworkElement source, Func<bool> tryFocus, int attempts)
        {
            _source = source;
            _tryFocus = tryFocus;
            _left = attempts;
            _source.LayoutUpdated += OnLayout;
            _source.Unloaded += OnUnloaded;
        }

        private void OnLayout(object? sender, object e)
        {
            if (_tryFocus() || --_left <= 0) Stop();
        }

        private void OnUnloaded(object sender, RoutedEventArgs e) => Stop();

        private void Stop()
        {
            _source.LayoutUpdated -= OnLayout;
            _source.Unloaded -= OnUnloaded;
        }
    }
}
