using System.Globalization;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The player's on-screen controls: shown by the D-pad or by A pausing, hidden after
/// <see cref="HideAfterMs"/> without input (also while paused, the owner's design), never while a
/// scrub preview is open.
/// </summary>
public sealed class PlaybackControlsState
{
    /// <summary>TvPlayerScreen.kt CONTROLS_AUTO_HIDE_MS.</summary>
    public const long HideAfterMs = 5_000;

    private NativeControlsState _state;

    public PlaybackControlsState(long hideAfterMs = HideAfterMs)
    {
        BaleCorePlaybackInput.bale_core_controls_state_init(ref _state, hideAfterMs);
    }

    public bool Visible => _state.Visible != 0;

    public void Show(long nowMs) => BaleCorePlaybackInput.bale_core_controls_state_show(ref _state, nowMs);

    /// <summary>Any key while the controls are up keeps them up.</summary>
    public void Input(long nowMs) => BaleCorePlaybackInput.bale_core_controls_state_input(ref _state, nowMs);

    public void Hide() => BaleCorePlaybackInput.bale_core_controls_state_hide(ref _state);

    public bool ShouldHide(long nowMs, bool scrubbing) =>
        BaleCorePlaybackInput.bale_core_controls_state_should_hide(in _state, nowMs, (byte)(scrubbing ? 1 : 0)) != 0;
}

/// <summary>
/// The focused scrubber's preview (TvPlayerScrubber.kt): Left/Right move a preview in steps, Select
/// commits it as one seek, Back/Down cancels it. Playback is untouched until the commit.
/// </summary>
public sealed class PlaybackScrub
{
    public const double StepSeconds = 10;

    private NativeScrubState _state;

    public PlaybackScrub()
    {
        BaleCorePlaybackInput.bale_core_scrub_init(ref _state);
    }

    public double? Preview => _state.HasPreview != 0 ? _state.Preview : null;

    public bool Active => _state.HasPreview != 0;

    public double Nudge(double position, double? duration, bool forward) =>
        BaleCorePlaybackInput.bale_core_scrub_nudge(
            ref _state,
            position,
            (byte)(duration.HasValue ? 1 : 0),
            duration.GetValueOrDefault(),
            (byte)(forward ? 1 : 0));

    /// <summary>The target to seek to, or null when there was no preview.</summary>
    public double? Commit() =>
        BaleCorePlaybackInput.bale_core_scrub_commit(ref _state, out var target) != 0 ? target : null;

    public void Cancel() => BaleCorePlaybackInput.bale_core_scrub_cancel(ref _state);
}

/// <summary>The title block above the scrubber (TvPlayerScreen.kt tvPlayerEyebrow).</summary>
public static class PlaybackControlsText
{
    /// <summary>
    /// "SEVERANCE · S2:E4" for an episode, "MOVIE · 2026" for a film; a series' extra shows its series alone and a film's
    /// extra its year. Null when there is nothing.
    /// </summary>
    public static string? Eyebrow(ItemDetail detail)
    {
        if (detail.Type == "episode" && !string.IsNullOrWhiteSpace(detail.Title))
        {
            var code = detail.SeasonNumber is { } season && detail.EpisodeNumber is { } episode
                ? EpisodeCode.Format(season, episode, detail.EpisodeNumberEnd) : null;
            return string.Join(" · ", new[] { detail.Title.Trim(), code }.Where(part => part is not null)).ToUpperInvariant();
        }

        // tvPlayerEyebrow: any item with a series title shows that series; a series' extra has no episode code.
        if (!string.IsNullOrWhiteSpace(detail.SeriesTitle)) return detail.SeriesTitle.Trim().ToUpperInvariant();

        var kind = detail.Type == "movie" ? "Movie" : null;
        var year = detail.Year is > 0 and { } y ? y.ToString(CultureInfo.InvariantCulture) : null;
        var line = string.Join(" · ", new[] { kind, year }.Where(part => part is not null));
        return line.Length == 0 ? null : line.ToUpperInvariant();
    }

    /// <summary>The episode's own title for an episode, the title otherwise.</summary>
    public static string Title(ItemDetail detail) =>
        detail.Type == "episode" && !string.IsNullOrWhiteSpace(detail.Subtitle) ? detail.Subtitle.Trim() : detail.Title;
}

/// <summary>
/// A held trigger (owner's map): the press itself does nothing. Released before <see cref="DelayMs"/>
/// it is a tap, which skips; held past it, a steady scan starts from the current position (no skip
/// first) and moves a preview at <see cref="ContentSecondsPerSecond"/> until the release, which
/// commits it as one seek. No speed ladder.
/// </summary>
public sealed class PlaybackHoldScan
{
    /// <summary>Long enough to tell a tap from a hold, short enough that a hold scans at once.</summary>
    public const long DelayMs = 250;
    public const double ContentSecondsPerSecond = 60;

    private NativeHoldScanState _state;

    public PlaybackHoldScan(long delayMs = DelayMs, double rate = ContentSecondsPerSecond)
    {
        BaleCorePlaybackInput.bale_core_hold_scan_init(ref _state, delayMs, rate);
    }

    /// <summary>The scan's preview; null until the hold has lasted the delay.</summary>
    public double? Target => _state.HasTarget != 0 ? _state.Target : null;

    public bool Held => _state.Direction != 0;

    public int Direction => _state.Direction;

    public void Press(bool forward, long nowMs) =>
        BaleCorePlaybackInput.bale_core_hold_scan_press(ref _state, (byte)(forward ? 1 : 0), nowMs);

    /// <summary>Advance a running scan; <paramref name="origin"/> seeds it when the delay has just passed.</summary>
    public double? Tick(long nowMs, double origin, double? duration) =>
        BaleCorePlaybackInput.bale_core_hold_scan_tick(
            ref _state,
            nowMs,
            origin,
            (byte)(duration.HasValue ? 1 : 0),
            duration.GetValueOrDefault(),
            out var target) != 0
            ? target
            : null;

    /// <summary>The release: the scan's target to seek to, or null for a plain tap.</summary>
    public double? Release() =>
        BaleCorePlaybackInput.bale_core_hold_scan_release(ref _state, out var target) != 0 ? target : null;
}
