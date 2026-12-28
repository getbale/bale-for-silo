using System.Globalization;

namespace Bale.Core.Playback;

/// <summary>A time in a film, as the player's controls write it (texts.rs's <c>clock</c> in native/bale-app draws them).</summary>
public static class PlaybackTransportFeedback
{
    public static string Clock(double seconds, bool forceHours = false)
    {
        var total = double.IsFinite(seconds) && seconds > 0 ? (long)Math.Min(seconds, int.MaxValue) : 0;
        var hours = total / 3600;
        var minutes = total % 3600 / 60;
        var rest = total % 60;
        return hours > 0 || forceHours
            ? string.Create(CultureInfo.InvariantCulture, $"{hours}:{minutes:00}:{rest:00}")
            : string.Create(CultureInfo.InvariantCulture, $"{minutes}:{rest:00}");
    }
}
