using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Playback;

/// <summary>Which skip pill shows in the player's bottom-end slot (TvPlayerScreen.kt TvPlayerOverlays).</summary>
public enum SkipPillKind
{
    /// <summary>The intro prompt's ask offer (TvIntroAutoSkipBanner.kt, introSkip_pill_skip).</summary>
    SkipIntro,
    /// <summary>The intro prompt's always undo, under its "Intro skipped" caption (introSkip_pill_undo).</summary>
    WatchIntro,
    /// <summary>The manual recap pill (TvMarkerSkipPill, marker_skipRecap).</summary>
    SkipRecap,
    /// <summary>The manual credits pill (TvMarkerSkipPill, marker_skipCredits).</summary>
    SkipCredits,
}

/// <summary>The skip pill on screen.</summary>
/// <param name="Label">The action's words.</param>
/// <param name="Caption">The small line above the pill (only the undo's "Intro skipped"), or null.</param>
/// <param name="Progress">The countdown fill, 0 to 1; 0 for the untimed marker pill.</param>
/// <param name="Timed">The intro prompt's pills run a timer; the marker pill shows as long as its range plays.</param>
/// <param name="TakesFocus">
/// The intro pill takes focus as it appears (TvIntroAutoSkipBanner.kt autoFocus); the marker pill never does
/// (TvMarkerSkipPill autoFocus = false).
/// </param>
/// <param name="Run">Changes with each fresh intro offer, so the page can focus a new pill once.</param>
public sealed record SkipPill(SkipPillKind Kind, string Label, string? Caption, double Progress, bool Timed, bool TakesFocus, int Run);

/// <summary>A seek the skip markers ask for: the pill's action or an automatic skip.</summary>
public readonly record struct SkipMarkerSeek(double Target, SkipPillKind Kind, bool Automatic);

/// <summary>What the player knows at one tick (<see cref="PlaybackSkipMarkers.Update"/>).</summary>
public readonly record struct SkipMarkerFacts
{
    /// <summary>Source seconds: the playhead, or the target of a seek still in flight (where playback is heading).</summary>
    public double Position { get; init; }
    public MarkerTimeline? Markers { get; init; }
    /// <summary>The playing file (the attempt keys its own decisions; a new attempt resets them); null offers nothing.</summary>
    public string? FileKey { get; init; }
    public IntroSkipMode Mode { get; init; }
    /// <summary><c>playback.auto_skip_credits</c>.</summary>
    public bool AutoSkipCredits { get; init; }
    public PromptActivity Activity { get; init; }
    /// <summary>
    /// The mount presented its first frame and has not failed. Before that nothing is offered or skipped (silo-apple
    /// markerPlaybackHasStarted): the start's progress reporting must not race a seek.
    /// </summary>
    public bool Presented { get; init; }
    /// <summary>A mount is loading (a reload, not a rebuffer): the marker pill hides (TvPlayerScreen.kt playbackUnavailable).</summary>
    public bool Loading { get; init; }
    public long NowMs { get; init; }
}

/// <summary>
/// The player's skip markers (silo-android TvPlayerViewModel.kt / TvPlayerScreen.kt, with tvOS for the credits setting):
/// <list type="bullet">
/// <item>The intro: <see cref="IntroSkipPrompt"/>, driven by <c>playback.intro_skip_mode</c>.</item>
/// <item>Recap and credits: a manual pill while the playhead is inside an occurrence (MarkerSkipTarget.kt
/// markerSkipTarget, recap first when ranges overlap), only while no intro pill shows (tvManualMarkerSkipTarget) and
/// never during a reload. It has no timer and never takes focus.</item>
/// <item><c>playback.auto_skip_credits</c>: Android TV stores the switch but its player never reads it; this follows
/// silo-apple PlayerViewModel.swift CreditsAutoSkipPolicy: entering a credits occurrence skips it once, and a manual
/// Skip Credits marks its occurrence too, so neither skips it again.</item>
/// </list>
/// Credits never move Up Next (Android <c>e580e1811</c>: "credits drive only Skip Credits"); a skip whose target is the
/// end of the file ends playback (<see cref="EndsPlayback"/>), which raises Up Next as any end does.
/// </summary>
public sealed class PlaybackSkipMarkers(long promptMs = IntroSkipPrompt.PromptMs, long pauseGraceMs = IntroSkipPrompt.PauseGraceMs)
{
    public const string SkipIntroLabel = "Skip Intro";
    public const string WatchIntroLabel = "Watch Intro";
    public const string IntroSkippedCaption = "Intro skipped";
    public const string SkipCreditsLabel = "Skip Credits";
    public const string SkipRecapLabel = "Skip Recap";

    /// <summary>How close to the end of the file a skip may land and still be the end of it.</summary>
    public const double EndSlackSeconds = 1;

    /// <summary>
    /// A skip to <paramref name="target"/> ends playback instead of seeking: it lands at, past, or within
    /// <see cref="EndSlackSeconds"/> of the end of a file of known <paramref name="duration"/>. Android TV's credits skip
    /// seeks to the occurrence's end, clamped to the duration (TvPlayerScreen.kt handleManualMarkerSelect,
    /// TvPlayerViewModel.kt seekImmediate), and ExoPlayer ends the stream on a seek to its end, so Up Next opens at once
    /// (STATE_ENDED: onApproachingEnd(videoEnded = true)). The console's fast seek lands on the keyframe before the target
    /// instead (9 s before the end on a 0.1.790 check), so the last seconds played and Up Next came about 20 s after the
    /// press; the player takes its end-of-media path at once instead.
    /// </summary>
    public static bool EndsPlayback(double target, double? duration) =>
        BaleCoreSkipMarkers.bale_core_skip_markers_ends_playback(target, duration.HasValue ? (byte)1 : (byte)0, duration ?? 0) != 0;

    private readonly SkipMarkersHandle _handle = BaleCoreSkipMarkers.bale_core_skip_markers_create(promptMs, pauseGraceMs);

    /// <summary>The pill to show, or null. The page still hides it while a menu, Up Next or the error screen covers it.</summary>
    public SkipPill? Pill { get; private set; }

    /// <summary>Re-evaluates the pills; returns an automatic skip the caller must seek to (always's intro, or credits).</summary>
    public unsafe SkipMarkerSeek? Update(SkipMarkerFacts facts)
    {
        var timeline = (facts.Markers ?? MarkerTimeline.Empty).Handle;
        var flags = (facts.AutoSkipCredits ? BaleCoreSkipMarkers.FlagAutoSkipCredits : 0u)
            | (facts.Presented ? BaleCoreSkipMarkers.FlagPresented : 0u)
            | (facts.Loading ? BaleCoreSkipMarkers.FlagLoading : 0u);
        fixed (char* keyPtr = facts.FileKey)
        {
            BaleCoreSkipMarkers.bale_core_skip_markers_update(
                _handle,
                timeline,
                facts.Position,
                keyPtr,
                facts.FileKey is not null ? (nuint)facts.FileKey.Length : 0,
                facts.FileKey is not null ? (byte)1 : (byte)0,
                (byte)facts.Mode,
                (byte)facts.Activity,
                flags,
                facts.NowMs,
                out var result);
            Pill = DecodePill(result);
            return DecodeSeek(result);
        }
    }

    /// <summary>
    /// The pill's action: the intro prompt's (its end, or its start for the undo), else the marker pill's, re-read at the
    /// press (TvPlayerScreen.kt handleManualMarkerSelect). Null when no pill shows.
    /// </summary>
    public unsafe SkipMarkerSeek? Select(SkipMarkerFacts facts)
    {
        var timeline = (facts.Markers ?? MarkerTimeline.Empty).Handle;
        fixed (char* keyPtr = facts.FileKey)
        {
            BaleCoreSkipMarkers.bale_core_skip_markers_select(
                _handle,
                timeline,
                facts.Position,
                keyPtr,
                facts.FileKey is not null ? (nuint)facts.FileKey.Length : 0,
                facts.FileKey is not null ? (byte)1 : (byte)0,
                out var result);
            Pill = DecodePill(result);
            return DecodeSeek(result);
        }
    }

    /// <summary>
    /// Back while the intro pill shows: hide it and resolve the intro (consumed); false otherwise, so the press goes on.
    /// The marker pill takes no Back (TvPlayerScreen.kt's BackHandler only knows the intro and buffering pills).
    /// </summary>
    public bool Back()
    {
        if (BaleCoreSkipMarkers.bale_core_skip_markers_dismiss(_handle) == 0) return false;
        Pill = null;
        return true;
    }

    /// <summary>A new attempt: every intro and credits decision starts over.</summary>
    public void Reset()
    {
        BaleCoreSkipMarkers.bale_core_skip_markers_reset(_handle);
        Pill = null;
    }

    private static SkipPill? DecodePill(in SkipMarkersTickResult result)
    {
        if (result.HasPill == 0) return null;
        var kind = (SkipPillKind)result.PillKind;
        var (label, caption) = kind switch
        {
            SkipPillKind.SkipIntro => (SkipIntroLabel, (string?)null),
            SkipPillKind.WatchIntro => (WatchIntroLabel, IntroSkippedCaption),
            SkipPillKind.SkipRecap => (SkipRecapLabel, null),
            _ => (SkipCreditsLabel, null),
        };
        return new SkipPill(kind, label, caption, result.PillProgress, result.PillTimed != 0, result.PillTakesFocus != 0, result.PillRun);
    }

    private static SkipMarkerSeek? DecodeSeek(in SkipMarkersTickResult result) =>
        result.HasSeek != 0 ? new SkipMarkerSeek(result.SeekTarget, (SkipPillKind)result.SeekKind, result.SeekAutomatic != 0) : null;
}
