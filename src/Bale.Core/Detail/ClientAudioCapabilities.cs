namespace Bale.Core.Detail;

/// <summary>The audio fields of shared/src/commonMain/kotlin/org/siloserver/silo/model/playback/PlaybackModels.kt's ClientCodecCapabilities.</summary>
public sealed record ClientAudioCapabilities(IReadOnlyList<string> DecodeCodecs, AudioPassthroughCapabilities? Passthrough = null);

public sealed record AudioPassthroughEntry(string Codec, IReadOnlyList<int> ChannelCounts);

public sealed record AudioPassthroughCapabilities(IReadOnlyList<string> Codecs, int MaxChannels = 2,
    IReadOnlyList<AudioPassthroughEntry>? Entries = null);
