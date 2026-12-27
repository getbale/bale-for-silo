using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media.Playback;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// The player's controls, options, pills, Up Next, notices and start screen are Rust (<see cref="PlayerFace"/>). This page tells
/// it what happens to the film and does what it asks for. The element that it draws in is in PlayerPage.FaceLayer.cs.
/// </summary>
public sealed partial class PlayerPage : IPlayerFaceHost
{
    /// <summary>Null when it couldn't be opened, and once the viewer has left.</summary>
    private PlayerFace? _face;
    private readonly UISettings _motion = new();
    private ulong _attempts;
    /// <summary>The film has shown a picture in this visit.</summary>
    private bool _filmBegan;
    /// <summary>What went out for the next episode's start as soon as it was clear that it follows.</summary>
    private PlaybackHeadStart? _nextHeadStart;
    /// <summary>The version notice that was shown last; 0 for none.</summary>
    private long _versionToast;

    private void OpenFace()
    {
        if (_request is not { } request) return;
        var isDebugUrl = false;
#if DEBUG_SERVER
        isDebugUrl = request.DebugUrl is not null;
#endif
        _face = PlayerFace.Open(Session.Client,
            new(request.Detail, request.Selection.FileId, request.OverridePosition, request.SuppressResumeRewind, isDebugUrl),
            XboxAudioCapabilities.Current, this, LogFailure);
    }

    /// <summary>The film goes on with the plan of an answer.</summary>
    private void TakePlan(Attempt attempt, PlaybackNewPlan answer)
    {
        attempt.Play!.Take(answer);
        TellPlan(attempt);
    }

    /// <summary>The play has another plan or other tracks than the face knows.</summary>
    private void TellPlan(Attempt attempt)
    {
        if (_face is not { } face || attempt.Play is not { } play) return;
#if DEBUG_SERVER
        if (attempt.DebugUrl is not null)
        {
            face.DebugTakePlan(play.Plan, DebugPlayUrlRequest.FileId);
            return;
        }
#endif
        face.TakePlan(play);
    }

    /// <summary>The controls name the tracks that play now.</summary>
    private void ShowTracks() => _face?.ShowTracks(_subtitles.Id);

    /// <summary>The film is over: the next episode, or back.</summary>
    private void EndFilm()
    {
        // The end of the media is no stall, and the plan stopped playing: its plan_summary goes out.
        BufferingMediaEnded();
        if (_face?.Tell(PlayerNews.FilmEnds) != true && !_leaving) _ = StopAndGoBackAsync();
    }

    PlayerFacts IPlayerFaceHost.ReadFacts()
    {
        var attempt = _attempt;
        var media = attempt?.Media;
        var session = media?.Player?.PlaybackSession;
        return new()
        {
            NowMs = Environment.TickCount64,
            Position = attempt is null ? _sourcePosition : SourcePosition(attempt),
            Duration = _duration ?? double.NaN,
            SkipTarget = _skipTarget ?? double.NaN,
            Rate = session?.PlaybackRate ?? 1,
            DaySeconds = DateTime.Now.TimeOfDay.TotalSeconds,
            Media = (uint)(session?.PlaybackState ?? MediaPlaybackState.None),
            Flags = PageFlags() | FilmFlags(attempt, media),
        };
    }

    private PlayerFlags PageFlags()
    {
        var flags = PlayerFlags.None;
        if (_active) flags |= PlayerFlags.Active;
        if (_leaving) flags |= PlayerFlags.Leaving;
        if (_suspended) flags |= PlayerFlags.Suspended;
        if (ErrorVisible) flags |= PlayerFlags.Error;
        if (_loading) flags |= PlayerFlags.Waits;
        if (_starting) flags |= PlayerFlags.Starting;
        if (_motion.AnimationsEnabled) flags |= PlayerFlags.Animations;
        if (_versionToast != 0 && Toasts.IsShowing(_versionToast)) flags |= PlayerFlags.NoticeShows;
        if (_faceHost is { FocusState: not FocusState.Unfocused }) flags |= PlayerFlags.HostFocused;
        return flags | _state switch
        {
            "loading" => PlayerFlags.Loading,
            "playing" or "paused" => PlayerFlags.Running,
            "error" => PlayerFlags.Failed,
            _ => PlayerFlags.None,
        };
    }

    private PlayerFlags FilmFlags(Attempt? attempt, Mount? media)
    {
        var flags = PlayerFlags.None;
        if (attempt is not null) flags |= PlayerFlags.HasAttempt;
        if (attempt is not null && CanSeek(attempt)) flags |= PlayerFlags.CanSeek;
        if (media is { Started: true }) flags |= PlayerFlags.Started;
        if (media is { Opened: true, Started: true, FailureQueued: false, Player: not null }) flags |= PlayerFlags.IsShown;
        if (_seeking) flags |= PlayerFlags.Seeking;
        if (_skipProcessing) flags |= PlayerFlags.Skipping;
        if (_bufferingEnded) flags |= PlayerFlags.Ended;
        return flags;
    }

    void IPlayerFaceHost.Carry(PlayerRequestKind kind, long number, double value, string text)
    {
        switch (kind)
        {
            case PlayerRequestKind.Log: Log.Info(text); break;
            case PlayerRequestKind.SeekTo: QueueSeekTo(value); break;
            case PlayerRequestKind.EndAt: EndAt(value); break;
            case PlayerRequestKind.Toggle: _ = RunPlaybackControlAsync(PlaybackControlRequest.Toggle, text); break;
            case PlayerRequestKind.PickAudio: _ = PickAsync(ChangeTracksAsync((int)number, null)); break;
            case PlayerRequestKind.PickSubtitle: _ = PickAsync(PickSubtitleAsync((int)number)); break;
            case PlayerRequestKind.AnswerPill: AnswerBufferingPill(number); break;
            case PlayerRequestKind.Retry: _ = RetryAsync(); break;
            case PlayerRequestKind.Leave: Leave(); break;
            case PlayerRequestKind.RecordReturn: SeriesReturn.Record(AppPage.ReadPlayed(text)); break;
            case PlayerRequestKind.BeginStart: BeginNextStart(); break;
            case PlayerRequestKind.ReadFigures: GiveFiguresNow(); break;
            case PlayerRequestKind.PlayNext: _ = PlayNextAsync(text); break;
            case PlayerRequestKind.GiveUp: GoBackFromHere(Frame); break;
            case PlayerRequestKind.CoverSubtitles: _subtitles.SetCovered(number != 0, (uint)value); break;
            case PlayerRequestKind.HideSubtitles: SubtitleLayer.Opacity = number != 0 ? 0 : 1; break;
            case PlayerRequestKind.ShowHost: ShowFaceHost(number != 0); break;
            case PlayerRequestKind.LetHostFocus: LetFaceHostFocus(number != 0); break;
            case PlayerRequestKind.FocusHost: FocusFaceHost(); break;
            case PlayerRequestKind.FocusPage: FocusPage(); break;
            case PlayerRequestKind.Announce: _faceHost?.FocusChanged(-1, text); break;
            case PlayerRequestKind.Toast: Toasts.Show(text); break;
            case PlayerRequestKind.ShowVersionNotice: _versionToast = Toasts.Show(text); break;
            case PlayerRequestKind.HideVersionNotice: Toasts.Hide(_versionToast); break;
        }
    }

    private void Leave()
    {
        if (!_leaving) _ = StopAndGoBackAsync();
    }

    /// <summary>
    /// A skip that reaches the end of the file ends playback there and then, as the stream's own end does: the console's fast seek
    /// would land on the keyframe before the target and play the last seconds first. The player pauses where it is, a queued seek is
    /// dropped (one in flight lands paused, ProcessSkipsAsync), and from here every position read is the target (SourcePosition),
    /// which goes to the server at once, as a landed seek's does.
    /// </summary>
    private void EndAt(double target)
    {
        if (!_active || _leaving || _suspended
            || _attempt is not { Media: { Opened: true, Started: true, FailureQueued: false } } attempt) return;
        attempt.EndedAt = target;
        _pendingSkipTarget = null;
        Pause(attempt);
        PostPosition(attempt, SourcePosition(attempt), paused: true);
        BufferingMediaEnded();
    }

    /// <summary>A pick from the Options shelf, which shows afterwards what became of it.</summary>
    private async Task PickAsync(Task change)
    {
        try { await change; }
        catch (Exception ex) { LogFailure("options track", ex); }
        _face?.Tell(PlayerNews.PickEnded);
    }

    /// <summary>The playback's figures for the Options shelf, as it opens.</summary>
    private void GiveFiguresNow()
    {
        try
        {
            if (_attempt is { } attempt) RefreshHudStats(attempt, sampleBandwidth: false);
            GiveFigures();
        }
        catch (Exception ex)
        {
            LogFailure("options figures", ex);
            _face?.GiveNoFigures();
        }
    }

    /// <summary>Those that were read last.</summary>
    private void GiveFigures()
    {
        var media = _attempt?.Media;
#if DEBUG_SERVER
        var hdrOutput = DebugHdrOutput;
#else
        var hdrOutput = _attempt?.Plan is not { } plan ? null
            : media?.Route.ConsoleToneMap == true ? "SDR / console tone map"
            : DisplayHdrPolicy.RequiresHdr10(plan) ? "HDR10 HDMI" : "SDR / server tone map";
        if (hdrOutput is not null && _attempt?.Plan is { } activePlan && DolbyVision7Policy.RequiresBaseLayer(activePlan))
            hdrOutput += " · Dolby Vision 7 → HDR10 base layer";
#endif
        _face?.GiveFigures(_hudStats, new PlaybackStatsDisplay(DisplayHdrOutput.CurrentModeText(), hdrOutput,
            ToneMap: null, Engine: media?.Player?.Name, LateFrames: null));
    }

    /// <summary>The next episode is on its way: its tracks are chosen for the outputs of now, and the server can begin.</summary>
    private void BeginNextStart()
    {
        _face?.SetOutputs(XboxAudioCapabilities.Current);
        if (_attempt is { } attempt) _nextHeadStart = PlayerRequest.BeginStart(attempt.Client);
    }

    /// <summary>A fresh player for the next episode replaces this one, whose Back entry goes with it.</summary>
    private async Task PlayNextAsync(string start)
    {
        var frame = Frame;
        try
        {
            // First of all, while the face still has it.
            var (detail, tracks) = _face!.TakeNext(start, _request?.Detail.LibraryId);
            // The viewer left the app meanwhile: nothing plays by itself on a return (PL-8).
            if (_suspended) return;
            _leaving = true;
            await ShutdownAsync();
            if (!ReferenceEquals(frame?.Content, this)) return;
            if (frame.Navigate(typeof(PlayerPage), new PlayerRequest(detail, tracks) { HeadStart = _nextHeadStart }) && frame.BackStack.Count > 0)
                frame.BackStack.RemoveAt(frame.BackStack.Count - 1);
        }
        catch (Exception ex)
        {
            LogFailure("up next advance", ex);
            GoBackFromHere(frame);
        }
    }

    private void GoBackFromHere(Windows.UI.Xaml.Controls.Frame? frame)
    {
        if (ReferenceEquals(frame?.Content, this) && frame.CanGoBack) frame.GoBack();
    }
}
