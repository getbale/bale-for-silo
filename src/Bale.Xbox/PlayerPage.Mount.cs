using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// One film on the screen: what the page's flows know of it. Everything it is made of (reader, FFmpegInteropX, engine, system
/// controls) belongs to its <see cref="Film"/>, which is Rust and closes it on a thread of its own.
/// </summary>
public sealed partial class PlayerPage
{
    private sealed class Mount
    {
        public Mount(PlaybackMedia transport, FilmPlayer backend, CancellationToken cancellation)
        {
            (Transport, Backend) = (transport, backend);
            Cancellation = CancellationTokenSource.CreateLinkedTokenSource(cancellation);
            Token = Cancellation.Token;
        }

        /// <summary>What the plan says of its stream, and the title's clock. The film's reader has a connection of its own.</summary>
        public PlaybackMedia Transport { get; set; }
        public CancellationTokenSource Cancellation { get; }
        public CancellationToken Token { get; }
        /// <summary>This mount's film, from the reader's opening on.</summary>
        public FilmPlayer Backend { get; }
        public Film Film => Backend.Film;
        /// <summary>By which the subtitles know this mount. Never 0.</summary>
        public ulong Number => Film.Number;
        /// <summary>The film's reader was asked to open.</summary>
        public bool IsReading { get; set; }
        /// <summary>The player this mount drives, from the engine's opening to the close.</summary>
        public FilmPlayer? Player { get; set; }
        /// <summary>Where the film is seen.</summary>
        public FilmPicture? Picture { get; set; }
        /// <summary>Where the mount plays from, and the keyframes near it that will do.</summary>
        public PlaybackStartWindow Start { get; set; }
        /// <summary>A remux or an HLS film: one response from the place on, which can't go back.</summary>
        public bool IsForwardOnly => Transport.IsHls || Transport.IsProgressive;
        /// <summary>The film's range reader gave up on its latest read, so that the player's clock past it is not the title's.</summary>
        public bool ReadFailed => Film.Reads().File is { LastReadFailed: true };
        /// <summary>The source itself opens where the mount plays, a forward-only stream always: nobody has to seek there.</summary>
        public bool OpensAtStart { get => field || IsForwardOnly; set; }
        public bool StartPaused { get; set; }
        public TaskCompletionSource<bool> Opening { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public bool Opened { get; set; }
        public bool Started { get; set; }
        public double? PlayingFrom { get; set; }
        public bool FailureQueued { get; set; }
        /// <summary>This mount's start budget (PlayerPage.StartBudget.cs), from its creation to its first frame.</summary>
        public PlaybackStartBudget? StartBudget { get; set; }
        /// <summary>MountPlanAsync is still building this mount (under the lifecycle), as opposed to waiting for the first frame.</summary>
        public bool Mounting { get; set; } = true;
        /// <summary>The start budget ran out before the first frame.</summary>
        public bool StartBudgetRanOut { get; set; }
        public bool Reconnecting { get; set; }
        public long? PausedAt { get; set; }
        /// <summary>What this mount's film is opened with (native/bale-core/src/film_opening).</summary>
        public FilmOpening Opens { get; set; } = null!;
        public PlaybackRouteDecision Route { get; set; } = null!;
        // Set by StartSubtitles for pictures in the film itself: the film's source hands them over under the token.
        public int? SubtitleStreamIndex { get; set; }
        public ulong SubtitleSinkToken { get; set; }
        /// <summary>Network throughput for the Stats tab's Estimated bandwidth row (one sample a second).</summary>
        public PlaybackThroughputMeter Throughput { get; } = new();
        /// <summary>The film was to be decoded by rav1g: a software AV1 route with a usable rav1g.dll.</summary>
        public bool Rav1gRoute => Opens?.Source?.Rav1g == true;
        /// <summary>rav1g does decode it: dav1d didn't have to take over as it opened.</summary>
        public bool Rav1gActive => Film.Now().IsRav1g;
        /// <summary>The film's streams and who decodes them, as the statistics read them last.</summary>
        public FilmFigures? Figures { get; set; }
        /// <summary>FFmpegInteropX has opened the film.</summary>
        public bool HasSource => Figures is { Video: not null } or { Audio: not null };
#if DEBUG_SERVER
        /// <summary>bale-debug.sh start-budget hang: "open" never finishes opening, "ready" never reports MediaOpened.</summary>
        public string? DebugHang { get; init; }
        /// <summary>Why a debug file must not play although it opened.</summary>
        public DebugPlayUrlException? DebugRefusal { get; set; }
        public DebugStageGpuTiming StageGpuTiming { get; } = DebugStageGpuTiming.Capture();
        /// <summary>The source peak of this mount's tone-map stage (stream metadata or config), logged once per change.</summary>
        public DebugToneMapPeak ToneMapPeak { get; } = DebugToneMapPeak.Capture();
        /// <summary>The media engine did not open this mount's source: a debug file says so on its error screen.</summary>
        public bool EngineRefused { get; set; }
        public bool SoftwareVideo => Opens?.Source?.SoftwareVideo == true;
        public DebugVideoMediaType? VideoMediaType { get; set; }
        /// <summary>The native sample observer, only with frame-log on.</summary>
        public NativeFrameDelivery? FrameDelivery { get; set; }
        public TimeSpan? CpuTime { get; set; }
        public long? CpuTimestamp { get; set; }
        public string? LastCpuFailure { get; set; }
        public int BufferingCount { get; set; }
        public long BufferingTicks { get; set; }
        public long? BufferingSince { get; set; }
#endif
    }

    private FilmPlayer NewFilm() => new(HearOfFilm, action => _ = DispatchAsync(action));

    private void DisposeMount(Attempt attempt)
    {
        // The player left or its media went: a version notice still showing goes with it.
        if (_versionToast != 0) Toasts.Hide(_versionToast);
        if (attempt.Media is not { } media) return;
#if DEBUG_SERVER
        var fps = RefreshHudStats(attempt, sampleBandwidth: false).FrameRate;
#endif
        attempt.Media = null;
        Cleanup("cancel mount", media.Cancellation.Cancel);
        Cleanup("dispose start budget", () => media.StartBudget?.Dispose());
        media.StartBudget = null;
        // Before the source closes: its last packets then find no decoder for closed captions.
        Cleanup("close the mount's subtitles", _subtitles.CloseMount);
        media.Opening.TrySetCanceled(media.Token);
#if DEBUG_SERVER
        Cleanup("detach frame delivery", () => media.FrameDelivery?.Dispose());
        media.FrameDelivery = null;
        PlaybackSmoothnessSnapshot? smoothness = null;
        // The next mount goes on with this playback's meter, maybe before an old decoder has shut down.
        if (media.Player is not null)
            media.Film.EngineClosed = () => smoothness = attempt.Smoothness.Read(PlaybackBackend.ClockSeconds, fps);
#endif
        Cleanup("close the film", () =>
        {
            var refusedPackets = media.Film.Close();
#if DEBUG_SERVER
            attempt.PacketSourceRefused |= refusedPackets;
#endif
        });
        media.Player = null;
        Cleanup("dispose picture", () => media.Picture?.Dispose());
        media.Picture = null;
        _mountClose = AwaitCloseAsync(_mountClose, media.Film.Closed);

        async Task AwaitCloseAsync(Task earlier, Task<bool> closed)
        {
            await earlier.ConfigureAwait(false);
            var releasedDevice = await closed.ConfigureAwait(false);
            Cleanup("dispose mount cancellation", media.Cancellation.Dispose);
#if DEBUG_SERVER
            if (smoothness is { } summary) LogSmoothnessSummary(summary, DebugDecoderLog.Snapshot(), fps);
            Log.Info("player resources: mount released=player,item-source,ffmpeg,streams,observer,video-presenter renderer_device="
                + (releasedDevice ? "released" : "unavailable"));
#endif
        }
    }

    /// <summary>The closes of the mounts before, one after another. Never fails.</summary>
    private Task _mountClose = Task.CompletedTask;

    /// <summary>
    /// Waits, without blocking the UI thread, for earlier mounts' close: before a new source opens, so that their decoder
    /// memory is gone, and before the page's idle trim. A close that never ends (a wrapper deadlock) is logged and passed
    /// after <see cref="MountCloseWaitMs"/>, so the page stays usable.
    /// </summary>
    private async Task WaitForMountCloseAsync(string reason)
    {
        var close = _mountClose;
        if (close.IsCompleted) return;
        if (await Task.WhenAny(close, Task.Delay(MountCloseWaitMs)) != close)
            Log.Info($"player: previous mount still closing after {MountCloseWaitMs} ms; continuing ({reason})");
    }

    private const int MountCloseWaitMs = 5000;

    private static void Cleanup(string operation, Action action)
    {
        try { action(); }
        catch (Exception ex) { LogFailure(operation, ex); }
    }
}
