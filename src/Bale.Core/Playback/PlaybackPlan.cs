using System.Text.Json;
using System.Text.Json.Serialization;

// What the server decides about a play (silo-server protocol_v3.go), as native/bale-core/src/playback_plan.rs hands it to C#
// and takes it back: only what Bale reads of it. A field the server left out, or sent as something else, is null.
// Classes, not records: a record's ToString() shows its members, and these hold stream addresses and grants. Never log them.
namespace Bale.Core.Playback;

/// <summary>The answer to a start or a replan: a plan, or the reason why there is none.</summary>
public sealed class PlaybackDecision
{
    public string? Outcome { get; set; }
    public string? SessionId { get; set; }
    public PlaybackPlan? PlaybackPlan { get; set; }
    public Terminal? Terminal { get; set; }
    public List<string>? ServerFeatures { get; set; }
}

/// <summary>Why nothing plays.</summary>
public sealed class Terminal
{
    public string? Reason { get; set; }
    public string? Message { get; set; }
    public bool? Retryable { get; set; }
}

/// <summary>How the server wants a file played. Everyone who holds one sees a change of it (<see cref="PlaybackReplan.WithLocalAudio"/>).</summary>
public sealed class PlaybackPlan
{
    public string? SessionId { get; set; }
    public string? PlanId { get; set; }
    public string? PlanAttemptKey { get; set; }
    public string? RequestedMediaFileId { get; set; }
    public string? EffectiveMediaFileId { get; set; }
    public string? Delivery { get; set; }
    public string? DecisionReason { get; set; }
    public StreamV3? Stream { get; set; }
    public TimelineV3? Timeline { get; set; }
    public PlaybackSource? Source { get; set; }
    public EffectiveRecipe? EffectiveRecipe { get; set; }
    public SelectedTracks? SelectedTracks { get; set; }
    public SubtitleDecision? Subtitle { get; set; }
    public string? SubtitleFidelityPolicy { get; set; }
    public ValidationClaims? Claims { get; set; }
    public List<Transformation>? Transformations { get; set; }
    public List<AppliedQuirk>? AppliedQuirks { get; set; }
    public List<string>? RuntimeCorrections { get; set; }
    public List<DegradationWarning>? DegradationWarnings { get; set; }
    public List<AvailableQuality>? AvailableQualities { get; set; }
    public string? ActiveQuality { get; set; }
}

/// <summary>Where the stream is and what it is. The name keeps the protocol's V3: System.IO has a Stream.</summary>
public sealed class StreamV3
{
    public string? Url { get; set; }
    public string? Protocol { get; set; }
    public string? Container { get; set; }
    public string? MimeType { get; set; }
    /// <summary>What a request for the stream carries besides the login.</summary>
    public Dictionary<string, string>? Headers { get; set; }
    public string? HeaderRefresh { get; set; }
}

/// <summary>Positions in seconds, of the title and in the stream that plays it. The name keeps the protocol's V3: XAML has a Timeline.</summary>
public sealed class TimelineV3
{
    public double? SourceStartSeconds { get; set; }
    public double? StreamOriginSeconds { get; set; }
    public double? PlayerStartSeconds { get; set; }
    public double? TimelineOffsetSeconds { get; set; }
    public double? SeekWindowStartSeconds { get; set; }
    public double? SeekWindowEndSeconds { get; set; }
    public bool? CanSeekAnywhere { get; set; }
}

/// <summary>The file the plan plays from.</summary>
public sealed class PlaybackSource
{
    public string? MediaFileId { get; set; }
    public string? Container { get; set; }
    public double? DurationSeconds { get; set; }
    public long? BitrateKbps { get; set; }
    public string? VideoCodec { get; set; }
    public string? VideoProfile { get; set; }
    public long? VideoLevel { get; set; }
    public long? Width { get; set; }
    public long? Height { get; set; }
    public double? FrameRate { get; set; }
    public long? BitDepth { get; set; }
    public string? DynamicRange { get; set; }
    public bool? Hdr10Plus { get; set; }
    public long? DolbyVisionProfile { get; set; }
    public long? DvBlCompatId { get; set; }
    public string? AudioCodec { get; set; }
    public long? AudioChannels { get; set; }
    public string? AudioLayout { get; set; }
}

/// <summary>What the plan makes of the source.</summary>
public sealed class EffectiveRecipe
{
    public string? SegmentContainer { get; set; }
    public long? BitrateKbps { get; set; }
    public string? VideoCodec { get; set; }
    public string? VideoSampleEntry { get; set; }
    public long? Width { get; set; }
    public long? Height { get; set; }
    public double? FrameRate { get; set; }
    public string? DynamicRange { get; set; }
    public string? AudioCodec { get; set; }
    public long? AudioChannels { get; set; }
    public string? AudioLayout { get; set; }
}

public sealed class SelectedTracks
{
    public TrackIdentity? Audio { get; set; }
    public TrackIdentity? Subtitle { get; set; }
}

public sealed class TrackIdentity
{
    public string? Id { get; set; }
    public long? Index { get; set; }
}

/// <summary>How the plan shows the chosen subtitles, and which ones the file has.</summary>
public sealed class SubtitleDecision
{
    public string? Mode { get; set; }
    public string? TrackId { get; set; }
    public SubtitleArtifact? Artifact { get; set; }
    public EmbeddedSubtitle? Embedded { get; set; }
    public HlsSubtitleRendition? HlsRendition { get; set; }
    public List<SubtitleInventoryItem>? Inventory { get; set; }
}

/// <summary>A subtitle file beside the stream.</summary>
public sealed class SubtitleArtifact
{
    public string? Url { get; set; }
    public string? MimeType { get; set; }
    public string? Format { get; set; }
    public double? TimingOriginSeconds { get; set; }
}

public sealed class EmbeddedSubtitle
{
    public long? StreamIndex { get; set; }
}

public sealed class HlsSubtitleRendition
{
    public string? GroupId { get; set; }
    public string? Name { get; set; }
    public long? Index { get; set; }
    public string? Format { get; set; }
    public string? MimeType { get; set; }
}

/// <summary>A subtitle track the file has, whether it plays or not.</summary>
public sealed class SubtitleInventoryItem
{
    public string? Source { get; set; }
    public long? StreamIndex { get; set; }
    public long? CombinedIndex { get; set; }
    public string? TrackId { get; set; }
    public string? Language { get; set; }
    public string? Codec { get; set; }
    public bool? Forced { get; set; }
    public bool? Default { get; set; }
    public string? Delivery { get; set; }
    public string? Url { get; set; }
    public string? FontBundleUrl { get; set; }
}

/// <summary>What the server promises about the stream.</summary>
public sealed class ValidationClaims
{
    public VideoClaims? Video { get; set; }
    public AudioClaims? Audio { get; set; }
    public SubtitleClaims? Subtitles { get; set; }
}

public sealed class VideoClaims
{
    public bool? Hdr10 { get; set; }
    public bool? Hdr10Plus { get; set; }
    public bool? Hlg { get; set; }
    public bool? DolbyVision { get; set; }
    public string? DolbyVisionReason { get; set; }
}

public sealed class AudioClaims
{
    public string? Codec { get; set; }
    public bool? Passthrough { get; set; }
    public bool? AtmosPreserved { get; set; }
    public string? DtsVariant { get; set; }
    public string? Reason { get; set; }
}

public sealed class SubtitleClaims
{
    public bool? BitmapOverlay { get; set; }
    public bool? BitmapSidecar { get; set; }
    public bool? AssStylingPreserved { get; set; }
    public string? Reason { get; set; }
}

/// <summary>A step between the file and the picture, and who does it.</summary>
public sealed class Transformation
{
    public string? Name { get; set; }
    public string? Executor { get; set; }
    public string? RecipeVersion { get; set; }
    public List<string>? ValidatedClaims { get; set; }
}

/// <summary>A rule of the server's for this kind of device that shaped the plan.</summary>
public sealed class AppliedQuirk
{
    public string? Id { get; set; }
    public string? Action { get; set; }
    public string? Reason { get; set; }
    public string? RegistryRevision { get; set; }
}

public sealed class DegradationWarning
{
    public string? Code { get; set; }
}

public sealed class AvailableQuality
{
    public string? Label { get; set; }
    public long? BitrateKbps { get; set; }
}

/// <summary>A plan as the native functions take it.</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    // The server never sends NaN or an infinity, but tests and replans can put one in a plan.
    NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals)]
[JsonSerializable(typeof(PlaybackPlan))]
internal sealed partial class PlaybackPlanJson : JsonSerializerContext;
