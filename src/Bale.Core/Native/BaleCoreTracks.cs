using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using PlaybackPlan = Bale.Core.Playback.PlaybackPlan;

namespace Bale.Core.Native;

/// <summary>
/// Thin C# bridge for `native/bale-core/src/track_preferences.rs` over `bale_core_call` (JSON).
/// </summary>
internal static class BaleCoreTracks
{
    public static string DetailOwnerId(ItemDetail detail) =>
        BaleCoreNative.Call("tracks.detail_owner_id", writer =>
        {
            writer.Text("series_id", detail.SeriesId);
            writer.WriteString("content_id", detail.ContentId);
        }, BaleCoreJson.Default.String);

    public static string? PlayerOwnerId(ItemDetail detail) =>
        BaleCoreNative.Call("tracks.player_owner_id", writer =>
        {
            writer.Text("item_type", detail.Type);
            writer.Text("series_id", detail.SeriesId);
            writer.WriteString("content_id", detail.ContentId);
        }, BaleCoreJson.Default.String);

    public static AudioPreferenceUpdate AudioChoice(FileVersion version, int ordinal)
    {
        var dto = BaleCoreNative.Call("tracks.audio_choice", writer =>
        {
            writer.Server("version", version);
            writer.WriteNumber("ordinal", ordinal);
        }, BaleCoreJson.Default.AudioPreferenceUpdateDto);
        return dto is null
            ? throw new ArgumentOutOfRangeException(nameof(ordinal))
            : ToAudioUpdate(dto);
    }

    public static SubtitlePreferenceUpdate SubtitleOff() =>
        ToSubtitleUpdate(BaleCoreNative.Call("tracks.subtitle_off", _ => { }, BaleCoreJson.Default.SubtitlePreferenceUpdateDto));

    public static SubtitlePreferenceUpdate SubtitleChoice(FileVersion version, int selectionIndex)
    {
        var dto = BaleCoreNative.Call("tracks.subtitle_choice", writer =>
        {
            writer.Server("version", version);
            writer.WriteNumber("selection_index", selectionIndex);
        }, BaleCoreJson.Default.SubtitlePreferenceUpdateDto);
        return dto is null
            ? throw new ArgumentOutOfRangeException(nameof(selectionIndex))
            : ToSubtitleUpdate(dto);
    }

    public static int? ResolveAudioOrdinal(AudioPreferenceUpdate choice, IReadOnlyList<AudioTrack> tracks) =>
        BaleCoreNative.Call("tracks.resolve_audio_ordinal", writer =>
        {
            writer.Server("choice", choice);
            writer.Server("tracks", tracks);
        }, BaleCoreJson.Default.NullableInt32);

    public static bool PlayerPlays(PlayerTrackPick pick, PlaybackPlan plan, string? requestedFileId) =>
        BaleCoreNative.Call("tracks.player_plays", writer =>
        {
            WritePick(writer, "pick", pick);
            writer.Server("plan", plan);
            writer.Text("requested_file_id", requestedFileId);
        }, BaleCoreJson.Default.Boolean);

    public static PlayerTrackPreferenceWrite? PlayerWriteFor(ItemDetail detail, PlaybackPlan plan, PlayerTrackPick pick, string? requestedFileId)
    {
        var dto = BaleCoreNative.Call("tracks.player_write_for", writer =>
        {
            WriteDetail(writer, "detail", detail);
            writer.Server("plan", plan);
            WritePick(writer, "pick", pick);
            writer.Text("requested_file_id", requestedFileId);
        }, BaleCoreJson.Default.PlayerTrackPreferenceWriteDto);
        return dto is null ? null : ToWrite(dto);
    }

    public static PlayerTrackSettleResultDto PlayerSettle(PlayerTrackPick? audio, PlayerTrackPick? subtitle,
        ItemDetail detail, PlaybackPlan plan, string? requestedFileId) =>
        BaleCoreNative.Call("tracks.player_settle", writer =>
        {
            WritePick(writer, "audio", audio);
            WritePick(writer, "subtitle", subtitle);
            WriteDetail(writer, "detail", detail);
            writer.Server("plan", plan);
            writer.Text("requested_file_id", requestedFileId);
        }, BaleCoreJson.Default.PlayerTrackSettleResultDto);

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
            writer.WriteString("kind", write.Kind == PlayerTrackKind.Audio ? "audio" : "subtitle");
        }, BaleCoreJson.Default.PlayerTrackChoiceReturnDto);
        return new PlayerTrackChoiceReturn(dto.OwnerId, dto.Audio, dto.Subtitle);
    }

    public static IReadOnlyList<PlayerTrackPlayed> ToPlayedList(PlayerTrackPlayedDto[] items)
    {
        var list = new List<PlayerTrackPlayed>(items.Length);
        foreach (var item in items)
        {
            var kind = item.Kind == "audio" ? PlayerTrackKind.Audio : PlayerTrackKind.Subtitle;
            list.Add(new PlayerTrackPlayed(kind, item.Write is null ? null : ToWrite(item.Write)));
        }
        return list;
    }

    private static void WritePick(Utf8JsonWriter writer, string name, PlayerTrackPick? pick)
    {
        writer.WritePropertyName(name);
        if (pick is null)
        {
            writer.WriteNullValue();
            return;
        }
        writer.WriteStartObject();
        writer.WriteString("kind", pick.Kind == PlayerTrackKind.Audio ? "audio" : "subtitle");
        writer.WriteNumber("index", pick.Index);
        writer.WriteString("file_id", pick.FileId);
        writer.WriteEndObject();
    }

    private static void WriteDetail(Utf8JsonWriter writer, string name, ItemDetail detail)
    {
        writer.WritePropertyName(name);
        writer.WriteStartObject();
        writer.WriteString("content_id", detail.ContentId);
        writer.Text("item_type", detail.Type);
        writer.Text("series_id", detail.SeriesId);
        writer.Server("versions", detail.Versions);
        writer.WriteEndObject();
    }

    private static AudioPreferenceUpdate ToAudioUpdate(AudioPreferenceUpdateDto dto) => new()
    {
        AudioTrackIndex = dto.AudioTrackIndex,
        AudioLanguage = dto.AudioLanguage,
        TrackSignature = dto.TrackSignature is null ? null : new AudioTrackSignature
        {
            Language = dto.TrackSignature.Language,
            Title = dto.TrackSignature.Title,
            EmbeddedTitle = dto.TrackSignature.EmbeddedTitle,
            Codec = dto.TrackSignature.Codec,
            Layout = dto.TrackSignature.Layout,
            Channels = dto.TrackSignature.Channels,
        },
    };

    private static SubtitlePreferenceUpdate ToSubtitleUpdate(SubtitlePreferenceUpdateDto dto) => new()
    {
        SubtitleLanguage = dto.SubtitleLanguage,
        SubtitleTrackIndex = dto.SubtitleTrackIndex,
        SubtitleMode = dto.SubtitleMode,
        TrackSignature = dto.TrackSignature is null ? null : new SubtitleTrackSignature
        {
            Source = dto.TrackSignature.Source,
            Language = dto.TrackSignature.Language,
            Codec = dto.TrackSignature.Codec,
            Label = dto.TrackSignature.Label,
            Forced = dto.TrackSignature.Forced,
            HearingImpaired = dto.TrackSignature.HearingImpaired,
        },
    };

    private static PlayerTrackPreferenceWrite ToWrite(PlayerTrackPreferenceWriteDto dto) => new(
        dto.OwnerId,
        Audio: dto.Audio is null ? null : ToAudioUpdate(dto.Audio),
        Subtitle: dto.Subtitle is null ? null : ToSubtitleUpdate(dto.Subtitle));
}

internal sealed record AudioTrackSignatureDto(string? Language, string? Title, string? EmbeddedTitle,
    string? Codec, string? Layout, long? Channels);

internal sealed record AudioPreferenceUpdateDto(long? AudioTrackIndex, string? AudioLanguage,
    AudioTrackSignatureDto? TrackSignature);

internal sealed record SubtitleTrackSignatureDto(string? Source, string? Language, string? Codec,
    string? Label, bool? Forced, bool? HearingImpaired);

internal sealed record SubtitlePreferenceUpdateDto(string? SubtitleLanguage, long? SubtitleTrackIndex,
    string? SubtitleMode, SubtitleTrackSignatureDto? TrackSignature);

internal sealed record PlayerTrackPreferenceWriteDto(string OwnerId, AudioPreferenceUpdateDto? Audio,
    SubtitlePreferenceUpdateDto? Subtitle);

internal sealed record PlayerTrackPlayedDto(string Kind, PlayerTrackPreferenceWriteDto? Write);

internal sealed record PlayerTrackSettleResultDto(bool ClearAudio, bool ClearSubtitle, PlayerTrackPlayedDto[] Played);

internal sealed record PlayerTrackChoiceReturnDto(string OwnerId, bool Audio, bool Subtitle);
