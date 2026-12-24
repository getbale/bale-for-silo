using System.Globalization;
using Windows.Foundation;
using static Bale.Xbox.Services.RustOverlayPieces;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.UI.ViewManagement;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private readonly UISettings _startMotion = new();
    private bool _startVisible, _startFade, _showStartTitle;
    private string? _startBackdrop, _startLogo;
    private string _startTitle = "", _startEpisode = "", _startStatus = "";
    private CancellationTokenSource? _startArtwork;
    private bool _playbackHasStarted;
    private readonly PlayerStartScreen _startScreen = new();
    private bool _finishingStartupSpinner;
    private bool _buffering;

    private List<Piece>? StartPieces(int layer)
    {
        if (!_startVisible) return null;
        var t = LayoutV2.Tokens;
        var pieces = new List<Piece>();
        var screen = new Rect(0, 0, t.Platform.Width, t.Platform.Height);
        double bar = t.SafeBottom - t.PlayerStartBarHeight;
        double status = bar - t.GapLarge - t.Body.LineHeight;
        double episode = status - (_startEpisode.Length == 0 ? 0 : t.Body.LineHeight);
        double logoBottom = episode - t.GapMedium;
        if (layer == 0)
        {
            pieces.Add(new BoxP(screen, 0, 0xFF000000, 0, 0));
            if (_startBackdrop is { } backdrop) pieces.Add(new PictureP(screen, 0, backdrop, t.PlayerStartBlur));
            pieces.Add(new StartShadeP(screen));
        }
        else if (layer == 1)
        {
            if (_startLogo is { } logo)
                pieces.Add(new PictureP(new Rect(t.ContentLeft, logoBottom - t.PlayerStartLogoHeight,
                    t.LogoMaxWidth, t.PlayerStartLogoHeight), 0, logo, Logo: true));
            // Rust keeps the fallback hidden until the logo decoder reports failure.
            if (_showStartTitle && _startTitle.Length > 0)
                pieces.Add(new TextP(new Rect(t.ContentLeft, logoBottom - t.PageTitle.LineHeight, t.LogoMaxWidth,
                    t.PageTitle.LineHeight), _startTitle, 700, t.PageTitle.Size, t.PageTitle.LineHeight, 0xFFFFFFFF, 1, false, false, null, 0));
        }
        else
        {
            void AddLine(string text, double y)
            {
                if (text.Length > 0) pieces.Add(new TextP(new Rect(t.ContentLeft, y, t.ContentWidth, t.Body.LineHeight),
                    text, 400, t.Body.Size, t.Body.LineHeight, LayoutColors.TextSecondary, 1, false, false, null, 0));
            }
            AddLine(_startEpisode, episode);
            AddLine(_startStatus, status);
            pieces.Add(new LoadingBarP(new Rect(t.ContentLeft, bar, t.ContentWidth, t.PlayerStartBarHeight),
                _startMotion.AnimationsEnabled, false));
        }
        if (layer != 0) pieces.Add(new ArtworkTextP());
        if (_startFade) pieces.Add(new FadeP(LayoutTokens.TopBarFadeMilliseconds));
        return pieces;
    }

    private void UpdateBufferingLook() => UpdateRustOverlay();

    private List<Piece>? BufferingPieces(double width, double height)
    {
        if (!_buffering) return null;
        var t = LayoutV2.Tokens;
        var pieces = new List<Piece>();
        double h = t.PlayerStartBarHeight;
        double y = t.SafeBottom - h;
        if (_controls.Visible || OptionsOpen)
        {
            // Centre of the 28 epx row above the clocks and button row.
            y = height - 87 - 15.48 - 8 - 14 - h / 2;
            pieces.Add(new LoadingBarP(new Rect(48, y, Math.Max(1, width - 96), h), _startMotion.AnimationsEnabled, true));
        }
        else
        {
            double top = y - t.PlayerBufferingShadeRise;
            pieces.Add(new BufferShadeP(new Rect(0, top, width, Math.Max(1, height - top))));
            pieces.Add(new LoadingBarP(new Rect(t.ContentLeft, y, t.ContentWidth, h), _startMotion.AnimationsEnabled, false));
        }
        return pieces;
    }

    private void ShowStartScreen()
    {
        if (_startVisible) return;
        _startVisible = true;
        UpdateSubtitleLift();
        UpdateRustOverlay();
        if (_request is not { } request) return;
        var detail = request.Detail;
        bool isEpisode = detail.Type == "episode";
        _startTitle = detail.Title;
        _startEpisode = !isEpisode ? "" : detail.EpisodeNumber is { } episode
            ? string.Join(" · ", new[] { EpisodeCode.Format(detail.SeasonNumber, episode, detail.EpisodeNumberEnd), detail.Subtitle }
                .Where(part => !string.IsNullOrWhiteSpace(part)))
            : detail.Subtitle ?? string.Empty;
        double position = PlaybackStartPosition.ForStartRequest(request.OverridePosition, detail.PlaybackPositionSeconds,
            request.SuppressResumeRewind ? 0 : PlaybackStartPosition.DefaultResumeRewindSeconds) ?? 0;
        _startStatus = position > 0
            ? string.Format(CultureInfo.CurrentCulture, "Resuming at {0}", PlaybackTransportFeedback.Clock(position))
            : "Starting";

        UpdateRustOverlay();
        _startArtwork = new CancellationTokenSource();
        _ = ShowStartBackdropAsync(detail.BackdropUrl, _startArtwork.Token);
        _ = ShowStartLogoAsync(detail, _startArtwork.Token);
    }

    private async Task ShowStartBackdropAsync(Uri? backdrop, CancellationToken cancellation)
    {
        if (backdrop is null) return;
        try
        {
            var path = await Artwork.CachedFileAsync(backdrop).WaitAsync(cancellation);
            if (cancellation.IsCancellationRequested) return;
            _startBackdrop = path;
            UpdateRustOverlay();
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
                logo = (await client.Detail.GetAsync(id, detail.LibraryId).WaitAsync(cancellation)).LogoUrl;
            if (logo is null || cancellation.IsCancellationRequested) return;

            var path = await Artwork.CachedFileAsync(logo).WaitAsync(cancellation);
            if (path is not null && !cancellation.IsCancellationRequested && _startScreen.AcceptLogo())
                _startLogo = path;
        }
        catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
        catch (Exception ex) { LogFailure("start logo", ex); }
        finally
        {
            if (!cancellation.IsCancellationRequested)
            {
                _showStartTitle = true;
                UpdateRustOverlay();
            }
        }
    }

    private async void FinishStartScreen(bool fade)
    {
        var run = _startArtwork;
        run?.Cancel();
        if (fade && _startMotion.AnimationsEnabled && _startVisible)
        {
            _startFade = true;
            UpdateRustOverlay();
            await Task.Delay(LayoutTokens.TopBarFadeMilliseconds);
            if (!_startFade || run != _startArtwork) return;
        }
        ClearStartScreen();
    }

    private void ClearStartScreen()
    {
        _startVisible = _startFade = _showStartTitle = false;
        _startArtwork?.Cancel();
        _startArtwork?.Dispose();
        _startArtwork = null;
        _startLogo = _startBackdrop = null;
        _startTitle = _startEpisode = _startStatus = "";
        _startScreen.Reset();
        UpdateRustOverlay();
        UpdateSubtitleLift();
    }
}
