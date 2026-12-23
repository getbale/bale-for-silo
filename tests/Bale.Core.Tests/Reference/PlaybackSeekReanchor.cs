using System.Text.Json;
using Bale.Core.Playback;

// The C# originals, before the Rust port (docs/rust-port.md), for differential tests only.
namespace Bale.Core.Tests.Reference;


/// <summary>PlaybackSessionManager.kt seekReanchorMismatch/hasSameSeekReanchorBaseRoute.</summary>
internal static class PlaybackSeekReanchor
{
    public const string Feature = "seek_reanchor_v1";

    public static bool Matches(PlaybackPlan current, PlaybackDecision decision, string sessionId, string fileId)
    {
        if (!PlaybackMessages.ValidatePlayable(decision).IsPlayable || decision.PlaybackPlan is not { } next
            || decision.ServerFeatures?.Contains(Feature) != true || decision.SessionId != sessionId
            || next.SessionId is { } session && session != sessionId) return false;
        var requested = current.RequestedMediaFileId ?? fileId;
        var effective = current.EffectiveMediaFileId ?? requested;
        var nextRequested = next.RequestedMediaFileId ?? requested;
        return next.PlanId == current.PlanId && next.PlanAttemptKey == current.PlanAttemptKey
            && nextRequested == requested && (next.EffectiveMediaFileId ?? nextRequested) == effective
            && next.Delivery == current.Delivery
            && next.Stream?.Protocol == current.Stream?.Protocol
            && next.Stream?.MimeType == current.Stream?.MimeType
            && next.Stream?.Container == current.Stream?.Container
            && next.Stream?.HeaderRefresh == current.Stream?.HeaderRefresh
            && Same(next.SelectedTracks, current.SelectedTracks)
            && Same(next.EffectiveRecipe, current.EffectiveRecipe)
            && Same(next.Claims, current.Claims)
            && next.Subtitle?.Mode == current.Subtitle?.Mode
            && next.Subtitle?.TrackId == current.Subtitle?.TrackId
            && next.Subtitle?.Artifact?.MimeType == current.Subtitle?.Artifact?.MimeType
            && next.Subtitle?.Artifact?.Format == current.Subtitle?.Artifact?.Format
            && Same(next.Subtitle?.HlsRendition, current.Subtitle?.HlsRendition)
            && next.SubtitleFidelityPolicy == current.SubtitleFidelityPolicy
            && SameSet(next.Transformations, current.Transformations)
            && SameSet(next.AppliedQuirks, current.AppliedQuirks)
            && (next.RuntimeCorrections ?? []).ToHashSet(StringComparer.Ordinal).SetEquals(current.RuntimeCorrections ?? []);
    }

    // Compare only route identity, not rotating stream grants, headers, timeline or expiration.
    private static bool Same<T>(T? left, T? right) where T : class => ReferenceEquals(left, right)
        || left is not null && right is not null && JsonSerializer.Serialize(left) == JsonSerializer.Serialize(right);

    private static bool SameSet<T>(IReadOnlyList<T>? left, IReadOnlyList<T>? right) where T : class =>
        (left ?? []).Select(value => JsonSerializer.Serialize(value)).ToHashSet(StringComparer.Ordinal)
            .SetEquals((right ?? []).Select(value => JsonSerializer.Serialize(value)));
}
