namespace Bale.Core.Playback;

/// <summary>
/// Where a film opens, in player seconds: on the last keyframe between <paramref name="From"/> and <paramref name="To"/>, or
/// exactly at <paramref name="Place"/> when there is none. From a keyframe the picture comes at once. Anywhere else the decoder
/// first works through the film since the last one: 1.5 s instead of 0.15 s on the console (docs/player-plan.md, "A film opens
/// where it plays").
/// </summary>
public readonly record struct PlaybackStartWindow(double Place, double From, double To)
{
    public static PlaybackStartWindow Exact(double place) => new(place, place, place);

    /// <summary>
    /// A resume. It starts 7 s before where the viewer stopped, to show what went before
    /// (<see cref="PlaybackStartPosition.ApplyResumeRewind"/>); 4 to 12 s do that as well.
    /// </summary>
    public static PlaybackStartWindow Resume(double place) => new(place, Math.Max(0, place - 5), place + 3);
}
