using System.Text.Json;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>
/// The tracks that a player remembers (native/bale-core/src/track_preferences.rs).
/// </summary>
internal static class BaleCoreTracks
{
    /// <summary>The answer of <c>bale_core_player_played_tracks</c>.</summary>
    public static PlayerTrackPlayed[] Played(ReadOnlySpan<byte> json) =>
        JsonSerializer.Deserialize(json, BaleCoreJson.Default.PlayerTrackPlayedDtoArray)!
            .Select(played => new PlayerTrackPlayed(KindOf(played.Kind), ToWrite(played.Write))).ToArray();

    public static string Word(PlayerTrackKind kind) => kind == PlayerTrackKind.Audio ? "audio" : "subtitle";

    public static PlayerTrackChoiceReturn ChoiceReturnWith(PlayerTrackChoiceReturn? pending, PlayerTrackPreferenceWrite write)
    {
        var dto = BaleCoreNative.Call("tracks.choice_return_with", writer =>
        {
            writer.WritePropertyName("pending");
            if (pending is null)
            {
                writer.WriteNullValue();
            }
            else
            {
                writer.WriteStartObject();
                writer.WriteString("owner_id", pending.OwnerId);
                writer.WriteBoolean("audio", pending.Audio);
                writer.WriteBoolean("subtitle", pending.Subtitle);
                writer.WriteEndObject();
            }
            writer.WriteString("owner_id", write.OwnerId);
            writer.WriteString("kind", Word(write.Kind));
        }, BaleCoreJson.Default.PlayerTrackChoiceReturnDto);
        return new PlayerTrackChoiceReturn(dto.OwnerId, dto.Audio, dto.Subtitle);
    }

    private static PlayerTrackKind KindOf(string word) => word == "audio" ? PlayerTrackKind.Audio : PlayerTrackKind.Subtitle;

    private static PlayerTrackPreferenceWrite? ToWrite(PlayerTrackPreferenceWriteDto? dto) =>
        dto is null ? null : new(dto.OwnerId, KindOf(dto.Kind), dto.Body);
}

internal sealed record PlayerTrackPreferenceWriteDto(string OwnerId, string Kind, JsonElement Body);

internal sealed record PlayerTrackPlayedDto(string Kind, PlayerTrackPreferenceWriteDto? Write);

internal sealed record PlayerTrackChoiceReturnDto(string OwnerId, bool Audio, bool Subtitle);
