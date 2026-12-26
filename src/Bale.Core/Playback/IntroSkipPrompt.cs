using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Playback;

/// <summary>How playback moves, as far as a skip pill's timer is concerned.</summary>
public enum PromptActivity
{
    /// <summary>The first frame is up and the clock runs.</summary>
    Playing,
    /// <summary>
    /// Playback wants to run but cannot: loading, a seek, a rebuffer. Freezes a running timer only after
    /// <see cref="IntroSkipPrompt.PauseGraceMs"/> (TvPlayerViewModel.kt settlingFalseEdges); never starts an offer.
    /// </summary>
    Stalled,
    /// <summary>The viewer paused (or the stream ended): freezes the timer at once.</summary>
    Paused,
}

/// <summary>Which pill a prompt shows.</summary>
public enum IntroPromptKind
{
    /// <summary><c>ask</c>: "Skip Intro". Select seeks to the intro's end.</summary>
    Skip,
    /// <summary><c>always</c>: the intro was already skipped. "Watch Intro" seeks back to its start.</summary>
    Undo,
    /// <summary>The offer after its timer ran out: back while the controls are up, untimed; it never takes focus or Back.</summary>
    Returned,
}

/// <summary>The intro pill on screen.</summary>
/// <param name="Run">Bumps with each fresh offer, so the page can tell a new pill (which takes focus) from a tick.</param>
/// <param name="RemainingMs">Time left on the timer as of the update.</param>
/// <param name="Running">False while a pause (or a long stall) freezes it.</param>
public sealed record IntroPromptPill(IntroPromptKind Kind, int Run, long RemainingMs, bool Running, long TotalMs)
{
    /// <summary>The fill: 0 when the timer starts, 1 exactly as it runs out (NoticeCountdownFill.kt).</summary>
    public double Progress => Kind == IntroPromptKind.Returned ? 0 : TotalMs <= 0 ? 1 : Math.Clamp(1 - RemainingMs / (double)TotalMs, 0, 1);
}

/// <summary>
/// The intro-skip pill's state machine: silo-android shared/.../domain/player/IntroAutoSkipController.kt (the TV app's),
/// which implements the <c>never</c> / <c>ask</c> / <c>always</c> tables of silo-server
/// docs/design/2026-08-16-intro-skip-mode.md ("Prompt behaviour"). Polled: the player calls <see cref="Update"/> on
/// every tick with the playhead, the intro occurrence for it (<see cref="MarkerTimeline.OccurrenceAt"/>), the mode and
/// the playback activity, and acts on the pill through <see cref="Select"/> and <see cref="Dismiss"/>.
/// <para>
/// The only seek it asks for itself is <c>always</c>'s immediate skip, which <see cref="Update"/> returns. Everything the
/// viewer triggers is returned by <see cref="Select"/>. The timer is wall-clock (the caller's <c>nowMs</c>), and the pill
/// exposes the time left, so the fill and the action cannot drift.
/// </para>
/// </summary>
public sealed class IntroSkipPrompt(long promptMs = IntroSkipPrompt.PromptMs, long pauseGraceMs = IntroSkipPrompt.PauseGraceMs)
{
    /// <summary>How long a timed skip pill stays (IntroAutoSkipController.DEFAULT_COUNTDOWN_SECONDS).</summary>
    public const long PromptMs = 10_000;

    /// <summary>The spec's <c>PLAYBACK_PAUSE_GRACE_MS</c> (TvPlayerViewModel.kt): a shorter stall is a rebuffer.</summary>
    public const long PauseGraceMs = 1_500;

    private readonly IntroPromptHandle _handle = BaleCoreSkipMarkers.bale_core_intro_prompt_create(promptMs, pauseGraceMs);

    /// <summary>The pill to show, or null.</summary>
    public IntroPromptPill? Pill { get; private set; }

    /// <summary>
    /// Re-evaluates the pill. Returns a position when <c>always</c> has just skipped an intro; the caller must seek there.
    /// </summary>
    /// <param name="position">The playhead in source seconds (a seek in flight: its target).</param>
    /// <param name="intro">The intro occurrence for the playhead (<see cref="MarkerTimeline.OccurrenceAt"/>), or null.</param>
    /// <param name="keyPrefix">Names the playback the intros belong to (attempt and file); null disables the pill.</param>
    /// <param name="controlsUp">The player's controls show, so an offer whose timer ran out returns untimed.</param>
    public unsafe double? Update(double position, MarkerRange? intro, string? keyPrefix, IntroSkipMode mode, PromptActivity activity, long nowMs,
        bool controlsUp = false)
    {
        fixed (char* keyPtr = keyPrefix)
        {
            BaleCoreSkipMarkers.bale_core_intro_prompt_update(
                _handle,
                position,
                intro.HasValue ? (byte)1 : (byte)0,
                intro?.Start ?? 0,
                intro?.End ?? 0,
                keyPtr,
                keyPrefix is not null ? (nuint)keyPrefix.Length : 0,
                keyPrefix is not null ? (byte)1 : (byte)0,
                (byte)mode,
                (byte)activity,
                controlsUp ? (byte)1 : (byte)0,
                nowMs,
                out var result);
            Pill = result.HasPill != 0
                ? new IntroPromptPill((IntroPromptKind)result.PillKind, result.PillRun, result.PillRemainingMs, result.PillRunning != 0, result.PillTotalMs)
                : null;
            return result.HasSeek != 0 ? result.SeekTarget : null;
        }
    }

    /// <summary>
    /// The pill's action (Select while it is focused, or the player's root Select while the controls are hidden).
    /// Resolves the intro, hides the pill, and returns where the caller must seek: the intro's end for the ask offer, its
    /// start for the always undo. Null when no pill is up, so a stray press does nothing.
    /// </summary>
    public double? Select()
    {
        if (BaleCoreSkipMarkers.bale_core_intro_prompt_select(_handle, out var target) == 0) return null;
        Pill = null;
        return target;
    }

    /// <summary>
    /// Back while the pill shows: hide it and resolve the intro without moving playback. True when a pill was
    /// dismissed, so the caller consumes the press only then and a second Back behaves normally.
    /// </summary>
    public bool Dismiss()
    {
        if (BaleCoreSkipMarkers.bale_core_intro_prompt_dismiss(_handle) == 0) return false;
        Pill = null;
        return true;
    }

    /// <summary>Forgets every decision, for when playback moves to other content (a new attempt).</summary>
    public void Reset()
    {
        BaleCoreSkipMarkers.bale_core_intro_prompt_reset(_handle);
        Pill = null;
    }
}
