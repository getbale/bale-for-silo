using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>A null choice means reset to Auto; a null overlay means use the server's answer.</summary>
public sealed record PendingSeriesAudioChoice(AudioPreferenceUpdate? Choice);

public static partial class PlaybackTrackChoices
{
    /// <summary>
    /// shared/src/commonMain/kotlin/org/siloserver/silo/model/playback/SeriesAudioChoice.kt's resolveOn:
    /// signature, remembered ordinal while its language matches, then closest language in catalog order.
    /// </summary>
    public static int? ResolveAudioOrdinal(AudioPreferenceUpdate choice, IReadOnlyList<AudioTrack> tracks) =>
        BaleCoreTracks.ResolveAudioOrdinal(choice, tracks);
}
