using System.Text.Json.Serialization;

namespace Bale.Core.Detail;

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(ClientAudioCapabilities))]
internal sealed partial class AutoTracksJson : JsonSerializerContext;
