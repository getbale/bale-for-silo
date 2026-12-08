using System.Globalization;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Playback;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private readonly UISettings _startMotion = new();
    private LoadingSweepBar? _startBar;
    private CancellationTokenSource? _startArtwork;
    private Storyboard? _startFade;
    private bool _playbackHasStarted;
    private bool _finishingStartupSpinner;

    private void ConfigureStartScreen()
    {
        var t = LayoutV2.Tokens;
        double barTop = t.SafeBottom - t.PlayerStartBarHeight;
        StartInfo.Margin = new Thickness(t.ContentLeft, 0, t.Platform.Width - t.ContentRight, t.Platform.Height - barTop);
        LayoutV2.TextLine(StartEpisode, t.Body);
        LayoutV2.TextLine(StartStatus, t.Body);
        foreach (var label in new[] { StartEpisode, StartStatus })
        {
            label.FontFamily = LayoutV2.Inter;
            label.Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextSecondary));
        }
        StartStatus.Margin = new Thickness(0, 0, 0, t.GapLarge);
        _startBar = new LoadingSweepBar(t.ContentWidth, t.PlayerStartBarHeight, LayoutTokens.PlayerStartSegmentFraction,
            LayoutTokens.PlayerStartTrackOpacity, new SolidColorBrush(LayoutV2.FromArgb(0xFFEDEDED)));
        StartBarSlot.Child = _startBar;
        StartBarSlot.Margin = new Thickness(t.ContentLeft, 0, t.Platform.Width - t.ContentRight, t.Platform.Height - t.SafeBottom);
    }

    private void ShowStartScreen()
    {
        if (StartScreen.Visibility == Visibility.Visible) return;
        StartScreen.Visibility = Visibility.Visible;
        _startBar?.SetActive(true);
        if (_request is not { } request) return;
        var detail = request.Detail;
        bool isEpisode = detail.Type == "episode";
        StartEpisode.Visibility = isEpisode ? Visibility.Visible : Visibility.Collapsed;
        StartEpisode.Text = detail.EpisodeNumber is { } episode
            ? string.Join(" · ", new[] { EpisodeCode.Format(detail.SeasonNumber, episode), detail.Subtitle }
                .Where(part => !string.IsNullOrWhiteSpace(part)))
            : detail.Subtitle ?? string.Empty;
        double position = PlaybackStartPosition.ForStartRequest(request.OverridePosition, detail.PlaybackPositionSeconds,
            request.SuppressResumeRewind ? 0 : PlaybackStartPosition.DefaultResumeRewindSeconds) ?? 0;
        StartStatus.Text = position > 0
            ? string.Format(CultureInfo.CurrentCulture, "Resuming at {0}", PlaybackTransportFeedback.Clock(position))
            : "Starting";

        _startArtwork = new CancellationTokenSource();
        _ = ShowStartBackdropAsync(detail.BackdropUrl, _startArtwork.Token);
    }

    private async Task ShowStartBackdropAsync(Uri? backdrop, CancellationToken cancellation)
    {
        if (backdrop is null) return;
        try
        {
            var t = LayoutV2.Tokens;
            await WideCardArt.LoadStartupBackdropAsync(StartBackdrop, backdrop, t.Platform.Width, t.Platform.Height,
                t.PlayerStartBlur, cancellation);
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex) { LogFailure("start backdrop", ex); }
    }

    private void FinishStartScreen(bool fade)
    {
        _startArtwork?.Cancel();
        _startBar?.SetActive(false);
        if (!fade || !_startMotion.AnimationsEnabled || StartScreen.Visibility != Visibility.Visible)
        {
            ClearStartScreen();
            return;
        }
        var motion = new Storyboard();
        var opacity = new DoubleAnimation { To = 0, Duration = TimeSpan.FromMilliseconds(LayoutTokens.TopBarFadeMilliseconds) };
        Storyboard.SetTarget(opacity, StartScreen);
        Storyboard.SetTargetProperty(opacity, "Opacity");
        motion.Children.Add(opacity);
        motion.Completed += (_, _) => ClearStartScreen();
        _startFade = motion;
        motion.Begin();
    }

    private void ClearStartScreen()
    {
        _startFade?.Stop();
        _startFade = null;
        _startArtwork?.Cancel();
        _startArtwork?.Dispose();
        _startArtwork = null;
        _startBar?.SetActive(false);
        StartScreen.Visibility = Visibility.Collapsed;
        WideCardArt.ClearSource(StartBackdrop);
    }
}
