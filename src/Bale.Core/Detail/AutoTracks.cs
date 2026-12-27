using System.Text.Json.Serialization;

namespace Bale.Core.Detail;

/// <summary>What decides the tracks nobody picked: the viewer's settings, and what the console can play.</summary>
public sealed record AutoTracks(string? AudioLanguage, SubtitleAutoContext? Subtitles, ClientAudioCapabilities Audio);

/// <summary>The viewer's own subtitle settings, over which a title lays the server's for it.</summary>
/// <param name="PreferredLanguage">Null: no preference. "" would be: no subtitles.</param>
public sealed record SubtitleAutoContext(string? PreferredLanguage, string? Mode = null, bool ShowForced = false);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(AutoTracks))]
internal sealed partial class AutoTracksJson : JsonSerializerContext;
