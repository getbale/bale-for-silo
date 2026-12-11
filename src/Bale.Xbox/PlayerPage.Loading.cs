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
    private readonly PlayerStartScreen _startScreen = new();
    private bool _finishingStartupSpinner;
    private LoadingSweepBar? _bufferingBar;
    private LoadingSweepBar? _scrubberBufferingBar;
    private bool _buffering;

    private void ConfigureStartScreen()
    {
        var t = LayoutV2.Tokens;
        double barTop = t.SafeBottom - t.PlayerStartBarHeight;
        StartInfo.Margin = new Thickness(t.ContentLeft, 0, t.Platform.Width - t.ContentRight, t.Platform.Height - barTop);
        StartLogoBox.Width = t.LogoMaxWidth;
        StartLogoBox.Height = t.PlayerStartLogoHeight;
        StartLogoBox.Margin = new Thickness(0, 0, 0, t.GapMedium);
        LayoutV2.TextLine(StartTitle, t.PageTitle);
        StartTitle.FontFamily = LayoutV2.Inter;
        StartTitle.Foreground = LayoutV2.White;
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

    /// <summary>B.4 Loading, player buffering (owner 12-07): the start screen's bar on the same line, over a bottom
    /// shade (black 55 % at the bottom edge to clear 30u above the bar); a second bar stands in for the timeline's
    /// track while the controls are up.</summary>
    private void ConfigureBufferingLook()
    {
        var t = LayoutV2.Tokens;
        var paper = new SolidColorBrush(LayoutV2.FromArgb(0xFFEDEDED));
        _bufferingBar = new LoadingSweepBar(t.ContentWidth, t.PlayerStartBarHeight, LayoutTokens.PlayerStartSegmentFraction,
            LayoutTokens.PlayerStartTrackOpacity, paper);
        BufferingBarSlot.Child = _bufferingBar;
        BufferingBarSlot.Margin = StartBarSlot.Margin;
        double barTop = t.SafeBottom - t.PlayerStartBarHeight;
        BufferingShade.Height = t.Platform.Height - barTop + t.PlayerBufferingShadeRise;
        var shade = new LinearGradientBrush { StartPoint = new Windows.Foundation.Point(0, 1), EndPoint = new Windows.Foundation.Point(0, 0) };
        byte alpha = (byte)Math.Round(255 * LayoutTokens.PlayerBufferingShadeOpacity);
        shade.GradientStops.Add(new GradientStop { Offset = 0, Color = Windows.UI.Color.FromArgb(alpha, 0, 0, 0) });
        shade.GradientStops.Add(new GradientStop { Offset = 1, Color = Windows.UI.Color.FromArgb(0, 0, 0, 0) });
        BufferingShade.Background = shade;
        _scrubberBufferingBar = new LoadingSweepBar(Math.Max(1, ScrubberTrack.ActualWidth), t.PlayerStartBarHeight,
            LayoutTokens.PlayerStartSegmentFraction, LayoutTokens.PlayerStartTrackOpacity, paper);
        ScrubberBufferingSlot.Child = _scrubberBufferingBar;
    }

    private void UpdateBufferingLook()
    {
        bool underControls = _buffering && TransportControls.Visibility == Visibility.Visible;
        bool onScreen = _buffering && !underControls;
        BufferingScreen.Visibility = onScreen ? Visibility.Visible : Visibility.Collapsed;
        _bufferingBar?.SetActive(onScreen);
        if (underControls) _scrubberBufferingBar?.SetWidth(ScrubberTrack.ActualWidth);
        ScrubberBufferingSlot.Visibility = underControls ? Visibility.Visible : Visibility.Collapsed;
        _scrubberBufferingBar?.SetActive(underControls);
        // The bar takes the track's place; the track keeps its layout so its width stays known.
        ScrubberTrack.Opacity = underControls ? 0 : 1;
    }

    private void ShowStartScreen()
    {
        if (StartScreen.Visibility == Visibility.Visible) return;
        StartScreen.Visibility = Visibility.Visible;
        UpdateSubtitleLift();
        _startBar?.SetActive(true);
        if (_request is not { } request) return;
        var detail = request.Detail;
        bool isEpisode = detail.Type == "episode";
        StartTitle.Text = detail.Title;
        StartEpisode.Visibility = isEpisode ? Visibility.Visible : Visibility.Collapsed;
        StartEpisode.Text = detail.EpisodeNumber is { } episode
            ? string.Join(" · ", new[] { EpisodeCode.Format(detail.SeasonNumber, episode, detail.EpisodeNumberEnd), detail.Subtitle }
                .Where(part => !string.IsNullOrWhiteSpace(part)))
            : detail.Subtitle ?? string.Empty;
        double position = PlaybackStartPosition.ForStartRequest(request.OverridePosition, detail.PlaybackPositionSeconds,
            request.SuppressResumeRewind ? 0 : PlaybackStartPosition.DefaultResumeRewindSeconds) ?? 0;
        StartStatus.Text = position > 0
            ? string.Format(CultureInfo.CurrentCulture, "Resuming at {0}", PlaybackTransportFeedback.Clock(position))
            : "Starting";

        _startArtwork = new CancellationTokenSource();
        _ = ShowStartBackdropAsync(detail.BackdropUrl, _startArtwork.Token);
        _ = ShowStartLogoAsync(detail, _startArtwork.Token);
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

    private async Task ShowStartLogoAsync(ItemDetail detail, CancellationToken cancellation)
    {
        try
        {
            Uri? logo = detail.LogoUrl;
            if (detail.Type == "episode" && detail.SeriesId is { } id && Session.Client is { } client)
                logo = (await client.Detail.GetAsync(id).WaitAsync(cancellation)).LogoUrl;
            if (logo is null || cancellation.IsCancellationRequested) return;

            // Not Artwork.Load: UiResidency.EnterPlayback releases every tracked bitmap once the page fade settles,
            // which emptied a logo that had already decoded (the title text was hidden by then, so the screen lost
            // its title) and left a later one blank. This bitmap is outside residency; ClearStartScreen drops it.
            var t = LayoutV2.Tokens;
            var image = await Artwork.LoadUnmanagedAsync(logo, (int)Math.Ceiling(t.LogoMaxWidth * 2), cancellation);
            if (image is null || cancellation.IsCancellationRequested) return;
            if (!_startScreen.AcceptLogo())
            {
                Log.Info("player: start logo already shown; keeping it");
                return;
            }
            StartLogo.Source = image;
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex) { LogFailure("start logo", ex); }
        finally
        {
            if (!cancellation.IsCancellationRequested && !_startScreen.LogoShown)
                StartTitle.Visibility = Visibility.Visible;
        }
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
        UpdateSubtitleLift();
        StartLogo.Source = null;
        StartTitle.Visibility = Visibility.Collapsed;
        _startScreen.Reset();
        WideCardArt.ClearSource(StartBackdrop);
    }
}
