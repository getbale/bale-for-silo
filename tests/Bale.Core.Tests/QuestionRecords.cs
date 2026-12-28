using System.Text.Json.Serialization;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

// What only the tests ask Rust with: the player that used these is in Rust itself (docs/player-flows.md).

/// <summary>What failed, for the body that asks for another plan.</summary>
/// <param name="Classification">The server's word for it.</param>
public sealed record PlaybackFailureV3(string Classification, string? Message = null);

/// <summary>How a film was opened that failed (native/bale-core/src/player_session/withdraw.rs).</summary>
internal sealed record PlaybackRouteDecision(bool UseFfmpeg, bool SoftwareVideo, string? VideoCodec, string? AudioCodec,
    bool SoftwareAudio = false, bool ConsoleToneMap = false, bool DolbyVisionBaseLayer = false);

/// <summary>A row of the C# originals' track menus.</summary>
internal sealed record PlaybackSelectorOption(string Title, string Detail, bool IsSelected,
    string? FileId = null, int? TrackIndex = null, string? EditionId = null, bool IsEnabled = true);

/// <summary>What decides the tracks nobody picked: the viewer's settings, and what the console can play.</summary>
internal sealed record AutoTracks(string? AudioLanguage, SubtitleAutoContext? Subtitles, ClientAudioCapabilities Audio);

/// <summary>The viewer's own subtitle settings, over which a title lays the server's for it.</summary>
/// <param name="PreferredLanguage">Null: no preference. "" would be: no subtitles.</param>
internal sealed record SubtitleAutoContext(string? PreferredLanguage, string? Mode = null, bool ShowForced = false);

/// <summary>What a start that no title page chose plays.</summary>
internal sealed record StartTracks(string? FileId, string? EditionId, int? AudioIndex, int? SubtitleIndex, bool StartsOver);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(AutoTracks))]
[JsonSerializable(typeof(StartTracks))]
internal sealed partial class QuestionJson : JsonSerializerContext;

internal static class Picks
{
    extension(PlaybackSelection)
    {
        /// <summary>Nothing picked: Rust decides.</summary>
        public static PlaybackSelection Auto => new();
    }
}
