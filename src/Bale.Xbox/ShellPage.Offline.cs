using Bale.Core.Connection;
using Bale.Xbox.Services;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>TvMainShell.kt / TvServerOfflinePill: a shell overlay, not a feed error or an offline navigation gate.</summary>
public sealed partial class ShellPage
{
    private void InitializeOfflinePill()
    {
        Loaded += (_, _) =>
        {
            AppSession.Heard += OnSessionNews;
            UpdateOfflinePill();
        };
        Unloaded += (_, _) => AppSession.Heard -= OnSessionNews;
    }

    private async void OnSessionNews(AppNews news)
    {
        if (news != AppNews.Reachability) return;
        try
        {
            await Dispatcher.RunAsync(CoreDispatcherPriority.Normal, UpdateOfflinePill);
        }
        catch (Exception ex)
        {
            Log.Error("Offline indicator", ex);
        }
    }

    private void UpdateOfflinePill()
    {
        var offline = AppSession.IsServerUnreachable;
        if (!offline && IsWithin(FocusManager.GetFocusedElement() as DependencyObject, OfflinePill)) FocusSelectedTab();
        OfflinePill.Visibility = offline ? Visibility.Visible : Visibility.Collapsed;
    }

    /// <summary>TvMainShell.kt retries discovery only: no sign-out, navigation, or replacement of cached content.</summary>
    private void OnOfflineRetryClick(object sender, RoutedEventArgs e) => AppSession.Retry();
}
