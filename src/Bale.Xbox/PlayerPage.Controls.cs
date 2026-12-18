using System.Globalization;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media;
using Windows.Media.Playback;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Transport input (TvPlayerRemoteKeyAction.kt): Play/Pause, Stop and skips from the controller,
/// keyboard and media remote, whether they arrive as keys or through the system media controls.
/// </summary>
public sealed partial class PlayerPage
{
    private readonly PlaybackTransportDedup _transportDedup = new();
    private readonly PlaybackControlsState _controls = new();
    private readonly PlaybackScrub _scrub = new();
    private readonly PlaybackHoldScan _holdScan = new();
    private readonly HashSet<VirtualKey> _handledSelectKeys = [];
    private VirtualKey? _holdKey;
    private long _lastControlsUpdate;

    /// <summary>App's key hook: true when the player acted on or swallowed the key.</summary>
    internal bool HandlePlayerKey(VirtualKey key, bool keyDown, bool firstDown)
    {
#if DEBUG_SERVER
        if (_enginePlayer is not null) return HandleEngineKey(key, keyDown, firstDown);
#endif
        try
        {
            if (!_active || _leaving) return false;
            if (ErrorVisible && key is VirtualKey.GamepadA or VirtualKey.Enter or VirtualKey.Space)
            {
                if (keyDown && firstDown) OnRetryClick(this, new RoutedEventArgs());
                return true;
            }
            // Any key keeps visible controls up; with them (or the error panel) up the D-pad and A
            // belong to focus navigation.
            if (keyDown) _controls.Input(Environment.TickCount64);
            // A press handled while the controls were hidden still owns its repeat and release.
            if (firstDown) _handledSelectKeys.Remove(key);
            else if (keyDown ? _handledSelectKeys.Contains(key) : _handledSelectKeys.Remove(key)) return true;
            // Releasing a held skip key ends its scan (a scan commits as one seek).
            if (!keyDown && _holdKey == key) EndHold(commit: true);
            var action = PlaybackRemoteKeys.Action((int)key, keyDown, firstDown,
                cleanPlayback: !ErrorVisible && (_layerFailed || !_controls.Visible && !UpNextVisible && !OptionsOpen
                    && !BufferingPillVisible),
                modifier: ModifierHeld());
            // Start screen: no controls, transport or Options before the first frame; only leaving acts.
            action = PlayerStartScreen.Gate(action, _playbackHasStarted);
            if (action is PlaybackKeyAction.Select or PlaybackKeyAction.RevealControls or PlaybackKeyAction.OpenOptions
                or PlaybackKeyAction.SkipBack or PlaybackKeyAction.SkipForward or PlaybackKeyAction.NextChapter or PlaybackKeyAction.PreviousChapter)
            {
                bool retry = _layerFailed;
                if (!EnsureRustPlayer(retry: true))
                {
                    _handledSelectKeys.Add(key);
                    return true;
                }
                if (retry && action is PlaybackKeyAction.Select or PlaybackKeyAction.RevealControls)
                {
                    _handledSelectKeys.Add(key);
                    if (UpNextVisible) FocusOverlay(OverlayFocus.PlayNext);
                    else if (!FocusBufferingPill()) ShowControls();
                    return true;
                }
            }
            switch (action)
            {
                case PlaybackKeyAction.None:
                    return false;
                case PlaybackKeyAction.PlayPause:
                    // Which route a remote's key takes on the console is logged once per press.
                    Log.Info("player: transport key=" + ((int)key).ToString(CultureInfo.InvariantCulture) + " play-pause");
                    if (_transportDedup.AcceptKey(Environment.TickCount64)) _ = RunPlaybackControlAsync(PlaybackControlRequest.Toggle, "key");
                    break;
                case PlaybackKeyAction.Select:
                    _handledSelectKeys.Add(key);
                    // The timed intro pill takes hidden A / Enter (TvPlayerScreen.kt's root handler),
                    // except during a trigger scan. Up from the controls reaches recap and credits.
                    if (!_holdScan.Held && _skipMarkers.Pill is { TakesFocus: true } && SelectSkipPill()) break;
                    goto case PlaybackKeyAction.RevealControls;
                case PlaybackKeyAction.RevealControls:
                    // The first D-pad or Select press only brings up the controls.
                    ShowControls();
                    break;
                case PlaybackKeyAction.OpenOptions:
                    if (OptionsOpen) CloseOptions();
                    else OpenOptions();
                    break;
                case PlaybackKeyAction.PreviousChapter:
                case PlaybackKeyAction.NextChapter:
                    QueueChapter(action == PlaybackKeyAction.NextChapter);
                    break;
                case PlaybackKeyAction.Stop:
                    Log.Info("player: transport key=" + ((int)key).ToString(CultureInfo.InvariantCulture) + " stop");
                    OnBack(closeControls: false);
                    break;
                case PlaybackKeyAction.SkipBack:
                case PlaybackKeyAction.SkipForward:
                    // Owner's map: a tap skips on release; a hold scans from here at once, with no skip.
                    var forward = action == PlaybackKeyAction.SkipForward;
                    _holdKey = key;
                    _holdScan.Press(forward, Environment.TickCount64);
                    break;
            }
            return true;
        }
        catch (Exception ex)
        {
            LogFailure("transport input", ex);
            return true;
        }
    }

    private static bool ModifierHeld()
    {
        var window = Window.Current?.CoreWindow;
        if (window is null) return false;
        return Down(VirtualKey.Control) || Down(VirtualKey.Menu) || Down(VirtualKey.LeftWindows) || Down(VirtualKey.RightWindows);
        bool Down(VirtualKey key) => (window.GetKeyState(key) & CoreVirtualKeyStates.Down) != 0;
    }

    private async Task RunPlaybackControlAsync(PlaybackControlRequest request, string route)
    {
        var (status, body) = await SetPlaybackAsync(request);
        if (!status.StartsWith("200", StringComparison.Ordinal))
            Log.Info($"player: transport {route} {request} not applied: {status} {body.Trim()}");
    }

    /// <summary>
    /// The system media controls (media remote, the Guide's media tile). MediaPlayer's command manager
    /// keeps owning them, so their status follows playback; Bale handles the commands so they take the
    /// same path as the keys: Play/Pause with state reporting, next/previous and fast-forward/rewind skip.
    /// </summary>
    private void AttachSystemControls(MediaPlayer player)
    {
        var commands = player.CommandManager;
        commands.IsEnabled = true;
        foreach (var behavior in new[] { commands.NextBehavior, commands.PreviousBehavior, commands.FastForwardBehavior, commands.RewindBehavior })
            behavior.EnablingRule = MediaCommandEnablingRule.Always;
        commands.PlayReceived += (_, args) => { args.Handled = true; SystemControl(player, PlaybackControlRequest.Play, null); };
        commands.PauseReceived += (_, args) => { args.Handled = true; SystemControl(player, PlaybackControlRequest.Pause, null); };
        commands.NextReceived += (_, args) => { args.Handled = true; SystemControl(player, null, true); };
        commands.FastForwardReceived += (_, args) => { args.Handled = true; SystemControl(player, null, true); };
        commands.PreviousReceived += (_, args) => { args.Handled = true; SystemControl(player, null, false); };
        commands.RewindReceived += (_, args) => { args.Handled = true; SystemControl(player, null, false); };
    }

    /// <summary>A system media command for <paramref name="source"/> (the mount's MediaPlayer or its backend).</summary>
    private void SystemControl(object source, PlaybackControlRequest? request, bool? skipForward) => _ = DispatchAsync(() =>
    {
        if (!_active || _leaving || _attempt?.Media is not { } media
            || !(ReferenceEquals(media.NativePlayer, source) || ReferenceEquals(media.Player, source))) return;
        if (request is { } control)
        {
            Log.Info("player: transport system=" + control);
            if (_transportDedup.AcceptSystem(Environment.TickCount64)) _ = RunPlaybackControlAsync(control, "system");
        }
        else if (skipForward is { } forward)
        {
            Log.Info("player: transport system=" + (forward ? "forward" : "back"));
            QueueSkip(forward);
        }
    });

    /// <summary>Bumpers: the previous or next chapter of the playing file, through the skip queue.</summary>
    private void QueueChapter(bool forward)
    {
        try
        {
            if (!_active || _leaving || _suspended || _attempt is not { Attached: true } attempt
                || !_skipProcessing && _replanFinished is null && attempt.Media is not { Opened: true, Started: true, FailureQueued: false }) return;
            var fileId = attempt.Plan?.Source?.MediaFileId ?? attempt.Start?.FileId;
            var chapters = attempt.Request.Detail.Versions.FirstOrDefault(version => version.FileId == fileId)?.Chapters ?? [];
            var origin = _skipTarget ?? SourcePosition(attempt);
            if (PlaybackChapters.Target(chapters.Select(chapter => chapter.StartSeconds), origin, forward) is not { } target) return;
            if (_duration is > 0 and { } end && double.IsFinite(end)) target = Math.Min(target, end);
            var index = chapters.Select(chapter => chapter.StartSeconds).OfType<double>().Order().ToList().FindIndex(start => Math.Abs(start - target) < 0.001);
            var chapter = chapters.FirstOrDefault(candidate => candidate.StartSeconds is { } start && Math.Abs(start - target) < 0.001);
            _skipLabel = string.IsNullOrWhiteSpace(chapter?.Title) ? index >= 0 ? $"Chapter {index + 1}" : "Start" : chapter!.Title!.Trim();
            _pendingSkipTarget = _skipTarget = target;
            ShowSkipFeedback((int)Math.Round(target - origin), target);
            if (!_skipProcessing) _ = ProcessSkipsAsync();
        }
        catch (Exception ex) { LogFailure("chapter input", ex); }
    }

    // ---- On-screen controls (TvPlayerScreen.kt TvPlayerIdleOverlay) ----

    private bool _showUpNextButton;

    private void UpdateUpNextButton()
    {
        var show = _nextEpisode is not null && !_advancing && _upNext.CanShowNow;
        if (_showUpNextButton == show) return;
        _showUpNextButton = show;
        SendRustPlayer();
    }

    private void OnUpNextButtonClick(object sender, RoutedEventArgs e)
    {
        if (!_active || _leaving || _advancing || _nextEpisode is null || !_upNext.ShowNow()) return;
        Log.Info("player: up next requested");
        ShowUpNextCard();
        UpdateUpNextButton();
    }

    private void ShowControls(string focus = "play-pause")
    {
        if (!_active || _leaving || _attempt is null || !EnsureRustPlayer()) return;
        _controls.Show(Environment.TickCount64);
        HideTransport();
        UpdateTrackValues();
        UpdateUpNextButton();
        RustControlsShown();
        FocusControl(focus);
        UpdateBufferingLook();
        UpdateSkipPillLift();
    }

    private void HideControls()
    {
        if (!_controls.Visible) return;
        _scrub.Cancel();
        _controls.Hide();
        RustControlsHidden();
        UpdateBufferingLook();
        UpdateSkipPillLift();
        // A focused skip pill keeps focus (it is not part of the controls); a buffering pill on screen takes focus back;
        // otherwise, clean playback: the page holds focus so the next key reaches the player again.
        if (SkipPillHasFocus()) return;
        if (!FocusBufferingPill()) Focus(FocusState.Programmatic);
    }

    /// <summary>Back: a scrub preview first, then the controls, then the player (TvPlayerScreen.kt).</summary>
    private bool BackClosesControls()
    {
        if (OptionsOpen)
        {
            CloseOptions();
            return true;
        }
        if (UpNextVisible && !_upNext.VideoEnded)
        {
            DismissUpNext();
            return true;
        }
        if (TrackMenuOpen)
        {
            CloseTrackMenu();
            return true;
        }
        // TvPlayerScreen.kt's BackHandler: a scrub preview owns Back first, then the intro pill (dismissed and resolved),
        // then the buffering pill.
        if (_controls.Visible && _scrub.Active)
        {
            _scrub.Cancel();
            UpdateControls(force: true);
            return true;
        }
        if (BackDismissesSkipPill()) return true;
        // The buffering pill's Back: Keep quality on the prompt, only hiding the undo pill (consumed either way).
        if (BackClosesBufferingPill()) return true;
        if (!_controls.Visible) return false;
        HideControls();
        return true;
    }

    private float _subtitleLift = float.NaN;

    /// <summary>
    /// TvPlayerScreen.kt liftSubtitlesClearOfControls: while the controls are up (not under the Options
    /// panel or Up Next) cues rise clear of the title, bar and buttons, which reach about 216 dp up; while
    /// the Options panel is open or the start screen is up they are hidden, so nothing reads through either. A composited
    /// translation of
    /// the whole layer (a cue placed at the top moves with it).
    /// </summary>
    private void UpdateSubtitleLift()
    {
        const float lift = 190; // 216 dp reach minus the cues' own bottom margin (~5% of 540).
        var target = _controls.Visible && !OptionsOpen && !UpNextVisible ? -lift : 0f;
        SubtitleLayer.Opacity = !_layerFailed && (OptionsOpen || _startVisible) ? 0 : 1;
        if (target == _subtitleLift) return;
        _subtitleLift = target;
        SubtitleLayer.TranslationTransition ??= new Vector3Transition { Duration = TimeSpan.FromMilliseconds(160) };
        SubtitleLayer.Translation = new System.Numerics.Vector3(0, target, 0);
    }

    /// <summary>OnTick: times and bar a few times a second, and the 5 s hide.</summary>
    private void UpdateControls(bool force = false)
    {
        try
        {
            UpdateSubtitleLift();
            // The Options shelf keeps the Rust controls' timeline and times moving while the XAML controls are down.
            if (!_controls.Visible && !_rustShelfOpen) return;
            var now = Environment.TickCount64;
            if (_controls.Visible && _controls.ShouldHide(now, _scrub.Active || TrackMenuOpen))
            {
                HideControls();
                return;
            }
            if (!force && now - _lastControlsUpdate < 250) return;
            _lastControlsUpdate = now;
            if (_attempt is not { } attempt) return;
            var session = attempt.Media?.Player?.PlaybackSession;
            var playing = session?.PlaybackState is MediaPlaybackState.Playing or MediaPlaybackState.Buffering or MediaPlaybackState.Opening;
            var position = _holdScan.Target ?? _scrub.Preview ?? _skipTarget ?? SourcePosition(attempt);
            var duration = _duration is > 0 and { } end && double.IsFinite(end) ? end : (double?)null;
            var hours = duration >= 3600;
            var elapsed = PlaybackTransportFeedback.Clock(position, forceHours: hours);
            var remaining = duration is { } total ? PlaybackTransportFeedback.Remaining(position, total) : "—";
            if (duration is { } known && !_scrub.Active)
            {
                var left = Math.Max(0, known - position);
                var speed = session?.PlaybackRate ?? 1;
                var wall = speed > 0 && double.IsFinite(speed) ? left / speed : left;
                var clock = DateTime.Now;
                if (wall > 0 && wall < (DateTime.MaxValue - clock).TotalSeconds) remaining += " · Ends " + clock.AddSeconds(wall).ToString("t");
            }
            _rustControls?.PlayerProgress(PlaybackTransportFeedback.Progress(position, duration), playing, _scrub.Active, elapsed, remaining);
        }
        catch (Exception ex) { LogFailure("controls", ex); }
    }

    /// <summary>OnTick: advance a held trigger's scan and show where it will land.</summary>
    private void UpdateHoldScan()
    {
        try
        {
            if (!_holdScan.Held) return;
            if (!_active || _leaving || _suspended || _attempt is not { } attempt)
            {
                EndHold(commit: false);
                return;
            }
            var started = _holdScan.Target is null;
            if (_holdScan.Tick(Environment.TickCount64, _skipTarget ?? SourcePosition(attempt), _duration) is not { } target) return;
            if (started) Log.Info("player: hold scan " + (_holdScan.Direction > 0 ? "forward" : "back"));
            _skipLabel = _holdScan.Direction > 0 ? "Fast-forward" : "Rewind";
            ShowSkipFeedback(0, target);
            _controls.Input(Environment.TickCount64);
            UpdateControls(force: true);
        }
        catch (Exception ex) { LogFailure("hold scan", ex); }
    }

    private void EndHold(bool commit)
    {
        _holdKey = null;
        var forward = _holdScan.Direction > 0;
        var target = _holdScan.Release();
        if (!commit) return;
        if (target is { } scanned) QueueSeekTo(scanned);
        else QueueSkip(forward);
    }

    private void OnScrubberClick(object sender, RoutedEventArgs e)
    {
        if (_scrub.Commit() is { } target)
        {
            QueueSeekTo(target);
        }
        else _ = RunPlaybackControlAsync(PlaybackControlRequest.Toggle, "scrubber");
        UpdateControls(force: true);
    }

    /// <summary>A committed scrub: one absolute seek through the skip queue.</summary>
    private void QueueSeekTo(double target)
    {
        try
        {
            if (!_active || _leaving || _suspended || _attempt is not { Attached: true } attempt
                || !_skipProcessing && _replanFinished is null && attempt.Media is not { Opened: true, Started: true, FailureQueued: false }) return;
            _skipLabel = null;
            _pendingSkipTarget = _skipTarget = target;
            if (!_skipProcessing) _ = ProcessSkipsAsync();
        }
        catch (Exception ex) { LogFailure("scrub commit", ex); }
    }

    private void OnSkipBackClick(object sender, RoutedEventArgs e) => QueueSkip(false);

    private void OnSkipForwardClick(object sender, RoutedEventArgs e) => QueueSkip(true);

    private void OnPlayPauseClick(object sender, RoutedEventArgs e)
    {
        _ = RunPlaybackControlAsync(PlaybackControlRequest.Toggle, "button");
        UpdateControls(force: true);
    }

    private void OnCloseClick(object sender, RoutedEventArgs e) => OnBack(closeControls: false);
}
