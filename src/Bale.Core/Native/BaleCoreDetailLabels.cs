using System.Collections.Concurrent;
using System.Globalization;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Native;

/// <summary>What the Detail page's values and its start on Auto depend on.</summary>
internal sealed record PlaybackSummaryInput(ItemDetail Detail, string? FileId, string? EditionId, int? AudioIndex, int? SubtitleIndex,
    string? PreferredQuality, bool AutomaticAudioKnown, int? AutomaticAudioOrdinal, SubtitleAutoContext? AutoContext);

internal sealed record VersionLabelsDto(string Compact, string Short, string Detail, string? Quality);

internal sealed record LandingPartsDto(string? Audio, string? Quality);

internal sealed record AudioValueDto(string Label, int? Ordinal);

/// <summary>Auto's subtitle as its catalog position and its combined selection index.</summary>
internal sealed record AutoSubtitleDto(int Ordinal, int Index);

internal sealed record SelectorMenuDto(bool Interactive, PlaybackSelectorOption[] Options);

internal sealed record PlaybackSummaryDto(string Version, string Audio, string Subtitles, string? EditorialAudio,
    string? EditorialSubtitles, string? EditorialQuality);

/// <summary>The Detail page's playback labels in native/bale-core (src/formatting/; docs/rust-port.md slice 26).</summary>
internal static class BaleCoreDetailLabels
{
    public static VersionLabelsDto Version(FileVersion version) => BaleCoreNative.Call("formatting.version_labels",
        writer => writer.Server("version", version), BaleCoreJson.Default.VersionLabelsDto);

    public static LandingPartsDto Landing(string? resolution, string? audioChannels) =>
        BaleCoreNative.Call("formatting.landing_parts", writer =>
        {
            writer.Text("resolution", resolution);
            writer.Text("audio_channels", audioChannels);
        }, BaleCoreJson.Default.LandingPartsDto);

    public static AudioValueDto AudioValue(FileVersion? version, int? selected, int? automatic) =>
        BaleCoreNative.Call("formatting.audio_value", writer =>
        {
            writer.Server("version", version ?? new FileVersion());
            writer.Number("selected", selected);
            writer.Number("automatic", automatic);
            WriteLanguageNames(writer, AudioLanguages(version));
        }, BaleCoreJson.Default.AudioValueDto);

    public static string SubtitleValue(FileVersion? version, int? selected, SubtitleAutoContext? context) =>
        BaleCoreNative.Call("formatting.subtitle_value", writer =>
        {
            writer.Server("version", version ?? new FileVersion());
            writer.Number("selected", selected);
            WriteAutoContext(writer, "auto_context", context);
            WriteLanguageNames(writer, SubtitleLanguages(version));
        }, BaleCoreJson.Default.String);

    /// <summary>Null when Auto shows no subtitle.</summary>
    public static AutoSubtitleDto? AutoSubtitle(IReadOnlyList<VersionSubtitleTrack> tracks, SubtitleAutoContext context) =>
        tracks.Count == 0 ? null : BaleCoreNative.Call("formatting.auto_subtitle", writer =>
        {
            writer.Server("tracks", tracks);
            WriteAutoContext(writer, "context", context);
        }, BaleCoreJson.Default.AutoSubtitleDto);

    public static int? SubtitleAfterVersionPick(int index, FileVersion? previous, FileVersion? next) =>
        BaleCoreNative.Call("formatting.subtitle_after_version_pick", writer =>
        {
            writer.WriteNumber("index", index);
            WriteSubtitleTracks(writer, "previous", previous);
            WriteSubtitleTracks(writer, "next", next);
        }, BaleCoreJson.Default.NullableInt32);

    public static int[] CombinedSubtitleIndexes(IReadOnlyList<VersionSubtitleTrack> tracks)
    {
        // The rule reads only whether a track is external.
        var buffer = new VersionSubtitleTrackFlag[tracks.Count];
        for (var i = 0; i < buffer.Length; i++) buffer[i] = new(tracks[i].External);
        return BaleCoreNative.Call("tracks.combined_subtitle_indexes", buffer,
            BaleCoreJson.Default.VersionSubtitleTrackFlagArray, BaleCoreJson.Default.Int32Array);
    }

    public static PlaybackSelectorStates SelectorStates(ItemDetail detail, PlaybackSelection selection) =>
        BaleCoreNative.Call("formatting.selector_states",
            writer => WriteVersionChoice(writer, detail, selection.FileId, selection.EditionId, preferredQuality: null),
            BaleCoreJson.Default.PlaybackSelectorStates);

    public static SelectorMenuDto SelectorMenu(PlaybackSelectorKind kind, ItemDetail detail, PlaybackSelection selection) =>
        BaleCoreNative.Call("formatting.selector_menu", writer =>
        {
            writer.WriteString("kind", kind switch
            {
                PlaybackSelectorKind.Edition => "edition",
                PlaybackSelectorKind.Version => "version",
                PlaybackSelectorKind.Audio => "audio",
                _ => "subtitles",
            });
            writer.WriteStartObject("select");
            WriteVersionChoice(writer, detail, selection.FileId, selection.EditionId, preferredQuality: null);
            writer.WriteEndObject();
            writer.Number("audio_index", selection.AudioIndex);
            writer.Number("subtitle_index", selection.SubtitleIndex);
            writer.Text("preferred_subtitle_language", detail.EffectiveSubtitleLanguage);
            WriteLanguageNames(writer, kind switch
            {
                PlaybackSelectorKind.Edition or PlaybackSelectorKind.Version => [],
                PlaybackSelectorKind.Audio => detail.Versions.SelectMany(AudioLanguages),
                _ => detail.Versions.SelectMany(SubtitleLanguages),
            });
        }, BaleCoreJson.Default.SelectorMenuDto);

    /// <summary>Null when the item has no version to show.</summary>
    public static PlaybackSummaryDto? Summary(PlaybackSummaryInput input) =>
        BaleCoreNative.Call("formatting.summary", writer => WriteSummary(writer, input), BaleCoreJson.Default.PlaybackSummaryDto);

    public static int? SubtitleLaunchIndex(PlaybackSummaryInput input) =>
        BaleCoreNative.Call("formatting.subtitle_launch_index", writer => WriteSummary(writer, input), BaleCoreJson.Default.NullableInt32);

    private static void WriteSummary(Utf8JsonWriter writer, PlaybackSummaryInput input)
    {
        var detail = input.Detail;
        writer.WriteStartObject("select");
        WriteVersionChoice(writer, detail, input.FileId, input.EditionId, input.PreferredQuality);
        writer.WriteEndObject();
        writer.Number("audio_index", input.AudioIndex);
        writer.Number("subtitle_index", input.SubtitleIndex);
        writer.WriteBoolean("automatic_audio_known", input.AutomaticAudioKnown);
        writer.Number("automatic_audio_ordinal", input.AutomaticAudioOrdinal);
        writer.Text("effective_subtitle_language", detail.EffectiveSubtitleLanguage);
        writer.Text("effective_subtitle_mode", detail.EffectiveSubtitleMode);
        if (detail.EffectiveShowForcedSubtitles is { } showForced) writer.WriteBoolean("effective_show_forced", showForced);
        else writer.WriteNull("effective_show_forced");
        writer.Server("effective_track_signature", detail.EffectiveSubtitleTrackSignature);
        WriteAutoContext(writer, "auto_context", input.AutoContext);
        WriteLanguageNames(writer, detail.Versions.SelectMany(version => AudioLanguages(version).Concat(SubtitleLanguages(version))));
    }

    private static void WriteVersionChoice(Utf8JsonWriter writer, ItemDetail detail, string? fileId, string? editionId,
        string? preferredQuality) =>
        WriteVersionChoice(writer, detail.Versions, DisplayVersionMatch.Current, fileId, detail.LastFileId, preferredQuality,
            detail.PlaybackVariants, editionId, detail.LastEditionKey, detail.PlaybackPositionSeconds > 0);

    /// <summary>The members of Rust's <c>formatting::SelectArgs</c>.</summary>
    public static void WriteVersionChoice(Utf8JsonWriter writer, IReadOnlyList<FileVersion> versions, DisplayVersionMatch? match,
        string? selectedFileId, string? lastFileId, string? preferredQuality, IReadOnlyList<PlaybackVariant>? variants,
        string? editionId, string? lastEditionKey, bool inProgress)
    {
        writer.Server("versions", versions);
        if (match is null) writer.WriteNull("match");
        else writer.Record("match", match, BaleCoreJson.Default.DisplayVersionMatch);
        writer.Text("selected_file_id", selectedFileId);
        writer.Text("last_file_id", lastFileId);
        writer.Text("preferred_quality", preferredQuality);
        writer.Server("variants", variants ?? []);
        writer.Text("edition_id", editionId);
        writer.Text("last_edition_key", lastEditionKey);
        writer.WriteBoolean("in_progress", inProgress);
    }

    private static void WriteAutoContext(Utf8JsonWriter writer, string name, SubtitleAutoContext? context)
    {
        if (context is null)
        {
            writer.WriteNull(name);
            return;
        }
        writer.WriteStartObject(name);
        writer.Text("preferred_language", context.PreferredLanguage);
        writer.Text("mode", context.Mode);
        writer.WriteBoolean("show_forced", context.ShowForced);
        writer.Text("audio_language", context.AudioLanguage);
        writer.Server("track_signature", context.TrackSignature);
        writer.WriteEndObject();
    }

    private static void WriteSubtitleTracks(Utf8JsonWriter writer, string name, FileVersion? version)
    {
        if (version is null)
        {
            writer.WriteNull(name);
            return;
        }
        writer.WriteStartObject(name);
        writer.Text("file_id", version.FileId);
        writer.Server("subtitle_tracks", version.SubtitleTracks);
        writer.WriteEndObject();
    }

    private static IEnumerable<string?> AudioLanguages(FileVersion? version) =>
        (version?.AudioTracks ?? []).Select(track => track.Language);

    private static IEnumerable<string?> SubtitleLanguages(FileVersion? version) =>
        (version?.SubtitleTracks ?? []).Select(track => track.Language);

    // Rust can't read .NET's culture data, so it says which codes a track language needs and C# looks their English
    // names up. Both answers never change, so they are kept: only a language not seen before costs a second call.
    private static readonly ConcurrentDictionary<string, KeyValuePair<string, string?>[]> LanguageNames = new(StringComparer.Ordinal);

    private static void WriteLanguageNames(Utf8JsonWriter writer, IEnumerable<string?> languages)
    {
        var tags = languages.OfType<string>().Distinct(StringComparer.Ordinal).ToArray();
        LearnLanguageNames(tags.Where(tag => !LanguageNames.ContainsKey(tag)).ToArray());
        writer.WriteStartObject("language_names");
        foreach (var (code, name) in tags.SelectMany(tag => LanguageNames[tag]).DistinctBy(entry => entry.Key, StringComparer.Ordinal))
        {
            writer.Text(code, name);
        }
        writer.WriteEndObject();
    }

    private static void LearnLanguageNames(string[] tags)
    {
        if (tags.Length == 0) return;
        var codes = BaleCoreNative.Call("language.culture_codes", tags, BaleCoreJson.Default.StringArray, BaleCoreJson.Default.StringArrayArray);
        for (var i = 0; i < tags.Length; i++)
        {
            LanguageNames[tags[i]] = codes[i].Select(code => KeyValuePair.Create(code, EnglishName(code))).ToArray();
        }
    }

    /// <summary>The culture's English name; "" for the invariant culture, null for one .NET doesn't know.</summary>
    private static string? EnglishName(string code)
    {
        try
        {
            var culture = CultureInfo.GetCultureInfo(code);
            if (culture.Name.Length == 0) return string.Empty;
            return culture.EnglishName is { Length: > 0 } name ? name : null;
        }
        catch (CultureNotFoundException)
        {
            return null;
        }
    }
}

/// <summary>A subtitle track's one field the combined index reads.</summary>
internal readonly record struct VersionSubtitleTrackFlag(bool? External);
