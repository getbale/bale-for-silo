using Bale.Core.Connection;
using Bale.Core.Detail;

namespace Bale.Core.Playback;

/// <summary>
/// Detail-to-start handoff from androidTvApp/src/androidMain/kotlin/org/siloserver/silo/tv/ui/screens/player/TvVideoPlaybackStarter.kt.
/// Pass the playable episode's detail, not its series/season container.
/// </summary>
public static class PlaybackStartBuilder
{
    public static PlaybackStartRequestV3 Build(ItemDetail detail, PlaybackSelection selection, string profileId,
        string attemptId, double? startPosition, DeviceCapabilities device, ClientIdentity identity)
    {
        var file = detail.Files.Start(selection, device);
        return file.Refused switch
        {
            "picked_file_gone" => throw new ArgumentException("The selected version is no longer available.", nameof(selection)),
            "nothing_playable" => throw new InvalidOperationException("This item has no playable version."),
            _ => BuildCore(file.FileId!, profileId, attemptId, startPosition, selection, device, identity, file.ManagesDynamicRange),
        };
    }

    /// <summary>fileId is the resolved Auto version; an explicit Detail version pick takes precedence.</summary>
    public static PlaybackStartRequestV3 Build(string fileId, string profileId, string attemptId, double? startPosition,
        PlaybackSelection selection, DeviceCapabilities device, ClientIdentity identity)
    {
        // No selected-version facts in this overload: never make an attempt-wide range promise.
        return BuildCore(fileId, profileId, attemptId, startPosition, selection, device, identity, false);
    }

    private static PlaybackStartRequestV3 BuildCore(string fileId, string profileId, string attemptId, double? startPosition,
        PlaybackSelection selection, DeviceCapabilities device, ClientIdentity identity, bool managesDynamicRange)
    {
        fileId = selection.FileId ?? fileId;
        ArgumentException.ThrowIfNullOrWhiteSpace(fileId);
        ArgumentException.ThrowIfNullOrWhiteSpace(profileId);
        ArgumentException.ThrowIfNullOrWhiteSpace(attemptId);
        if (startPosition is { } position && (!double.IsFinite(position) || position < 0))
            throw new ArgumentOutOfRangeException(nameof(startPosition));
        if (selection.AudioIndex is < 0) throw new ArgumentOutOfRangeException(nameof(selection));
        if (selection.SubtitleIndex is < -1) throw new ArgumentOutOfRangeException(nameof(selection));
        if (device.MaxChannels < 1) throw new ArgumentOutOfRangeException(nameof(device));
        if (device.VideoDecode.Any(decode => !decode.Hardware && !SoftwareDecodePolicy.FfmpegVideoCodecs.Contains(decode.Codec)))
            throw new ArgumentException("Software video decoding is restricted to the bundled FFmpeg decoders.", nameof(device));

        var passthrough = new AudioPassthroughCapabilities(device.AudioPassthroughCodecs, device.MaxChannels, device.PassthroughEntries);
        var caps = new ClientCodecCapabilities(device.VideoEvidence, device.AudioEvidence, device.VideoCodecs,
            device.HardwareVideoCodecs, device.VideoDecode, device.AudioDecodeCodecs, device.Containers,
            device.Hdr.Hdr10 || device.Hdr.Hdr10Plus || device.Hdr.Hlg || device.Hdr.DolbyVisionProfiles.Count > 0,
            device.Hdr, passthrough);
        var output = new PlaybackOutputContext(device.Hdr, passthrough)
        {
            CurrentSink = device.AudioPassthroughCodecs.Count > 0 ? "passthrough_sink" : "local_output",
            Display = new(device.DisplayHdrEvidence, device.Hdr),
        };
        var original = new DeliveryCapability
        {
            Enabled = device.OriginalHttpSupported,
            SupportedOnDevice = device.OriginalHttpSupported,
            Containers = device.Containers,
            VideoCodecs = device.VideoCodecs,
            AudioDecodeCodecs = device.AudioDecodeCodecs,
            AudioPassthroughCodecs = device.AudioPassthroughCodecs,
            MaxChannels = device.MaxChannels,
            HdrDetails = device.Hdr,
            Subtitles = device.Subtitles with { EmbeddedBitmap = false },
            // PlaybackCapabilityDetector.kt: only the untouched original executor maps and verifies
            // the catalog audio ordinal. Packaged outputs contain the server-selected stream alone.
            ValidatedClaims = OriginalClaims(device, managesDynamicRange),
            // ApplePlaybackV3Capabilities.swift: original-file client recipes never apply to
            // packaged bytes. The server separately gates this one on the live HDR10 output.
            Transformations = device.OriginalHttpSupported && device.OriginalDolbyVision7BaseLayerSupported
                ? [DolbyVision7Policy.Transformation] : [],
        };
        // PlaybackCapabilityDetector.kt keeps progressive off until a seekable transport exists. Bale's
        // is FFmpeg's non-seekable input plus seek_reanchor for every seek (PlaybackProgressive).
        var progressive = original with
        {
            Enabled = device.ProgressiveSupported,
            SupportedOnDevice = device.ProgressiveSupported,
            FailureReason = device.ProgressiveSupported ? null : "progressive_executor_unavailable",
            // candidate_routes_v3.go progressiveCandidate always writes fragmented MP4.
            Containers = ["mp4"],
            // FFmpeg reads the package like an original, with the same decoders (owner, 2026-11-16), but only
            // codecs verified in packages: the newly declared software codecs stay on the original file.
            VideoCodecs = original.VideoCodecs.Where(SoftwareDecodePolicy.PackagedVideoCodecs.Contains).ToArray(),
            AudioDecodeCodecs = original.AudioDecodeCodecs.Where(PlaybackProgressive.AudioCodecs.Contains).ToArray(),
            // In-container subtitles are an original_http claim only (the server reads it there).
            Subtitles = device.Subtitles with { NativeEmbedded = [] },
            Features = device.ProgressiveSupported ? [PlaybackProgressive.RangeRefusalFeature] : [],
            ValidatedClaims = [],
            Transformations = [],
        };
        var hls = original with
        {
            Enabled = device.HlsSupported,
            SupportedOnDevice = device.HlsSupported,
            Containers = ["m3u8", "hls"],
            // Through FFmpeg, HLS takes the original's codecs except AV1, which waits for the owner's GPU
            // decoder (2026-11-16). Windows' AdaptiveMediaSource cannot use FFmpeg's decoders or demuxer.
            VideoCodecs = device.HlsFfmpegSupported
                ? original.VideoCodecs.Where(codec => !string.Equals(codec, "av1", StringComparison.OrdinalIgnoreCase)
                    && SoftwareDecodePolicy.PackagedVideoCodecs.Contains(codec)).ToArray()
                : original.VideoCodecs.Where(codec => !SoftwareDecodePolicy.VideoCodecs.Contains(codec)
                    && !SoftwareDecodePolicy.DemuxedVideoCodecs.Contains(codec)).ToArray(),
            AudioDecodeCodecs = original.AudioDecodeCodecs.Where(codec => !SoftwareDecodePolicy.AudioCodecs.Contains(codec)).ToArray(),
            Subtitles = device.Subtitles with { NativeEmbedded = [] },
            ValidatedClaims = [],
            Transformations = [],
        };
        var context = new ClientPlaybackContext("tv", identity.ClientVersion ?? "unknown",
            DeviceContext(identity), output,
            new Dictionary<string, DeliveryCapability>
            {
                ["original_http"] = original,
                ["progressive"] = progressive,
                ["hls"] = hls,
            })
        {
            AppBuild = identity.ClientBuild,
            AppChannel = identity.ClientChannel,
        };

        // TvPlaybackSelectorRow.kt: Auto = null, subtitle Off = -1, explicit choices keep their ordinals.
        // android-shared/src/androidMain/kotlin/org/siloserver/silo/common/player/PlaybackSessionManager.kt
        // filters Off from the V3 body: the server rejects negative indexes and an absent pair means Off.
        var subtitle = selection.SubtitleIndex is >= 0 ? selection.SubtitleIndex : null;
        return new(fileId, profileId, attemptId, PlaybackProtocol.SoloClientFeatures(context, caps.VideoDecode), caps, context)
        {
            // This claim was checked against this version only; do not reuse it for alternate files.
            AllowAlternateVersions = managesDynamicRange ? false : null,
            StartPosition = startPosition,
            AudioTrackIndex = selection.AudioIndex,
            AudioTrackId = selection.AudioIndex is { } audio ? $"file:{fileId}:audio:{audio}" : null,
            SubtitleTrackIndex = subtitle,
            SubtitleTrackId = subtitle is { } index ? $"file:{fileId}:subtitle:{index}" : null,
        };
    }

    /// <summary>
    /// ApplePlaybackV3Capabilities.deviceContext sends manufacturer and model; silo-server records the model on its
    /// route events (playback_v3.go ClientModel) for admin diagnostics. On Xbox the model is the console's product
    /// name (EasClientDeviceInformation.SystemProductName, e.g. "Xbox Series X"), never the owner's device name.
    /// Elsewhere nothing is sent. The contract bounds both fields to 128 characters.
    /// </summary>
    internal static PlaybackDeviceContext DeviceContext(ClientIdentity identity)
    {
        var context = new PlaybackDeviceContext(identity.Platform);
        if (!string.Equals(identity.Platform, "xbox", StringComparison.Ordinal)) return context;
        var model = identity.DeviceModel?.Trim();
        return context with
        {
            Manufacturer = "Microsoft",
            Model = string.IsNullOrEmpty(model) ? null : model.Length > 128 ? model[..128] : model,
        };
    }

    /// <summary>Claims only the untouched original executor can honour (PlaybackCapabilityDetector.kt).</summary>
    internal static IReadOnlyList<string> OriginalClaims(DeviceCapabilities device, bool managesDynamicRange = false)
    {
        if (!device.OriginalHttpSupported) return [];
        var claims = new List<string>();
        if (device.OriginalAudioTrackSelectionSupported) claims.Add(PlaybackProtocol.ClientSelectedAudioTrackClaim);
        if (device.OriginalDolbyVision8BaseLayerSupported) claims.Add(PlaybackProtocol.ClientDolbyVision8BaseLayerClaim);
        if (managesDynamicRange) claims.Add(PlaybackProtocol.ClientManagedDynamicRangeClaim);
        return claims.AsReadOnly();
    }
}
