using Bale.Core;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

/// <summary>
/// Tells the player's subtitles (<see cref="PlayerSubtitles"/>, which are Rust) what happens to the film: each mount, the
/// panel and the video in it, the film's clock, the controls over it and how text is to look. They draw into SubtitleLayer.
/// Closed captions are in PlayerPage.Captions.cs. UI thread only.
/// </summary>
public sealed partial class PlayerPage
{
    private readonly PlayerSubtitles _subtitles;

    private PlayerSubtitles OpenSubtitles()
    {
        SubtitleLayer.SizeChanged += (_, _) => UpdateSubtitleLayout();
        // Not guaranteed to arrive on the XAML thread, so marshal like the MediaPlayer callbacks.
        SubtitleLayer.CompositionScaleChanged += (_, _) => _ = DispatchAsync(UpdateSubtitleLayout);
        return new(SubtitleLayer, () => _ = DispatchAsync(() => _subtitles.Step(SubtitleNow())));
    }

    private void AttachSubtitleSession(PlaybackBackendSession session)
    {
        session.NaturalVideoSizeChanged += OnSubtitleVideoSizeChanged;
        session.PlaybackRateChanged += OnSubtitleRateChanged;
    }

    private void DetachSubtitleSession(PlaybackBackendSession session)
    {
        session.NaturalVideoSizeChanged -= OnSubtitleVideoSizeChanged;
        session.PlaybackRateChanged -= OnSubtitleRateChanged;
    }

    private void OnSubtitleVideoSizeChanged(PlaybackBackendSession sender, object? args) => _ = DispatchAsync(() =>
    {
        if (ReferenceEquals(_attempt?.Media?.Player?.PlaybackSession, sender)) UpdateSubtitleLayout();
    });

    private void OnSubtitleRateChanged(PlaybackBackendSession sender, object? args) => _ = DispatchAsync(() =>
    {
        if (ReferenceEquals(_attempt?.Media?.Player?.PlaybackSession, sender)) PushSubtitleClock();
    });

    /// <summary>The panel, and the video's size once the pipeline knows it; until then subtitles use the whole panel.</summary>
    private SubtitlePanel CurrentSubtitlePanel()
    {
        var panel = new SubtitlePanel
        {
            Width = SubtitleLayer.ActualWidth,
            Height = SubtitleLayer.ActualHeight,
            ScaleX = SubtitleLayer.CompositionScaleX,
            ScaleY = SubtitleLayer.CompositionScaleY,
        };
        try
        {
            if (_attempt?.Media is { Opened: true, Player: { } player })
            {
                panel.VideoWidth = player.PlaybackSession.NaturalVideoWidth;
                panel.VideoHeight = player.PlaybackSession.NaturalVideoHeight;
            }
        }
        catch (Exception ex) { LogFailure("subtitle video size", ex); }
        return panel;
    }

    private void UpdateSubtitleLayout()
    {
        try { _subtitles.SetLayout(CurrentSubtitlePanel()); }
        catch (Exception ex) { LogFailure("subtitle layout", ex); }
    }

    /// <summary>Where the film is: the clock that skips, seeks and progress reports use, and whether and how fast it runs.</summary>
    private SubtitleMoment SubtitleNow()
    {
        var media = _attempt?.Media;
        var isCurrent = media is { FailureQueued: false } && IsCurrent(_attempt!, media);
        var player = isCurrent && media!.Opened ? media.Player : null;
        return new()
        {
            Mount = isCurrent ? media!.Number : 0,
            NowMs = Environment.TickCount64,
            Position = player is null ? _sourcePosition : SourcePosition(_attempt!),
            Rate = player?.PlaybackSession.PlaybackRate ?? 1,
            TimelineOffset = media?.Transport.Timeline.TimelineOffsetSeconds ?? 0,
            // "playing" only once the clock really moves (UpdatePlaybackState), not during the first load.
            IsPlaying = player is not null && _state == "playing" ? 1u : 0u,
            // A seek in flight reports a clock that is about to jump; SeekAsync tells the end of it.
            IsSeeking = _seeking ? 1u : 0u,
        };
    }

    /// <summary>
    /// The player's tick and every change of the clock. What changes nothing for the layer goes no further than Rust; a jump
    /// has to be told with <paramref name="force"/>.
    /// </summary>
    private void PushSubtitleClock(bool force = false)
    {
        try
        {
            if (_subtitles.SetClock(SubtitleNow(), force)) UpdateTrackValues();
        }
        catch (Exception ex) { LogFailure("subtitle clock", ex); }
    }

    /// <summary>
    /// Every mount, before its source is made: it gets the subtitle of its plan. The pictures of a stream in the film come
    /// from the source made next, which is told the stream and the token.
    /// </summary>
    private void StartSubtitles(Attempt attempt, Mount media)
    {
        try
        {
            var started = GiveSubtitle(attempt, media, isChange: false);
            (media.SubtitleStreamIndex, media.SubtitleSinkToken) = (started.Stream, started.Token);
        }
        catch (Exception ex) { LogFailure("subtitle plan", ex); }
    }

    /// <summary>The film goes on through the same source with the subtitle of the plan that the play just took.</summary>
    private void ChangeSubtitle(Attempt attempt, Mount media)
    {
        try
        {
            if (GiveSubtitle(attempt, media, isChange: true).NeedsNewPlan) AskForAnotherSubtitle(attempt, media);
        }
        catch (Exception ex) { LogFailure("subtitle plan", ex); }
    }

    private SubtitleStarted GiveSubtitle(Attempt attempt, Mount media, bool isChange)
    {
        // The place where this mount starts, before it has a clock.
        SourcePosition(attempt);
        int? stream = null;
#if DEBUG_SERVER
        // play-url sub=N: no server's plan names a stream of a debug file.
        stream = attempt.DebugUrl?.SubtitleStream;
#endif
        var start = new SubtitleStart(media.Number, CurrentSubtitlePanel(), SubtitleStyle(attempt.Client), stream, media.Route.UseFfmpeg,
            attempt.Replanned, attempt.SubtitleAppearanceRead.IsCompleted, isChange);
        var now = SubtitleNow();
        return attempt.Play!.InRust(viewer => _subtitles.Start(viewer, start, now));
    }

    /// <summary>
    /// The film's own track can't be drawn: the play's one failure replan has the server give it as a file or burn it in
    /// (silo-apple protocolV3LoadFailureRecovery).
    /// </summary>
    private void AskForAnotherSubtitle(Attempt attempt, Mount media) =>
        QueueFailure(attempt, media, 0, isDecoder: false, isNetwork: false, PlaybackEmbeddedSubtitleFailure.Failure);

    /// <summary>
    /// What SubRip and WebVTT cues are drawn in: the subtitle appearance (Settings › Subtitles), with the console's
    /// caption settings over it while Use Device Settings is on. ASS keeps its own styles and image subtitles their
    /// pixels (Android TV's SubtitleManager.kt applyAppearance; docs/parity-backlog.md lists what is left).
    /// </summary>
    private static SubtitleTextStyle SubtitleStyle(SiloClient client)
    {
        var settings = client.SubtitleSettings;
        return SubtitleTextStyle.For(settings.EffectiveAppearance(settings.MatchDevice ? SystemCaptions.Read() : null));
    }

    /// <summary>The appearance as the server resolves it when a playback starts; a failed read keeps the last one known.</summary>
    private async Task ReadSubtitleAppearanceAsync(Attempt attempt)
    {
        try { await attempt.Client.SubtitleSettings.RefreshAsync(); }
        catch (Exception ex) { LogFailure("subtitle appearance read", ex); }
        try
        {
            if (ReferenceEquals(_attempt, attempt)) _subtitles.SetStyle(SubtitleStyle(attempt.Client), SubtitleNow());
        }
        catch (Exception ex) { LogFailure("subtitle style", ex); }
    }

    /// <summary>What draws goes with the player's media, its D3D device included.</summary>
    /// <param name="keepFetched">A recovery keeps the text for the mount that follows.</param>
    private void DisposeSubtitles(bool keepFetched = false) => _subtitles.DropLayer(keepFetched);

#if DEBUG_SERVER
    internal string DebugSubtitleStats => _subtitles.DebugReport;

    internal (string Status, string Body) DebugLoadSubtitles(uint format, byte[] utf8, IReadOnlyList<(string Name, byte[] Data)> fonts)
    {
        const int notReady = unchecked((int)0x8007139F); // ERROR_INVALID_STATE
        var hr = _subtitles.DebugLoad(format, utf8, fonts, SubtitleNow());
        if (hr == notReady) return ("409 Conflict", "no active player pipeline\n");
        if (hr < 0) return ("500 Internal Server Error", $"subtitle overlay load failed hr=0x{unchecked((uint)hr):X8}\n");
        return ("200 OK", $"Loaded: fonts={fonts.Count}\n" + DebugSubtitleStats);
    }

    internal (string Status, string Body) DebugClearSubtitles()
    {
        _subtitles.Clear();
        return ("200 OK", "Cleared\n" + DebugSubtitleStats);
    }
#endif
}
