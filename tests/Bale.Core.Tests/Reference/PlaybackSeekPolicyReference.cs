namespace Bale.Core.Tests.Reference;

// The pure branches of PlayerPage.Seek.cs, with the page's inputs passed explicitly.
internal static class PlaybackSeekPolicyReference
{
    public static bool IsValidRequest(double seconds, double? duration)
    {
        if (!double.IsFinite(seconds) || seconds < 0 || seconds >= TimeSpan.MaxValue.TotalSeconds
            || duration is > 0 && seconds > duration) return false;
        return true;
    }

    public static bool NeedsNativeSeek(double position, double target) =>
        Math.Abs(position - target) > 0.000001;
}
