using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// C# originals of <see cref="PlaybackTrackChoices"/> and <see cref="PlayerTrackPreferences"/>, kept
/// for differential tests against the Rust port (docs/rust-port.md).
/// </summary>
internal static partial class ReferencePlaybackTrackChoices
{
    public static string OwnerId(ItemDetail detail) =>
        !string.IsNullOrWhiteSpace(detail.SeriesId) ? detail.SeriesId : detail.ContentId;

    public static AudioPreferenceUpdate Audio(FileVersion version, int ordinal)
    {
        var track = version.AudioTracks![ordinal];
        var signature = new AudioTrackSignature
        {
            Language = Clean(track.Language),
            Title = Clean(track.Title),
            EmbeddedTitle = Clean(track.EmbeddedTitle),
            Codec = Clean(track.Codec),
            Layout = Clean(track.Layout),
            Channels = track.Channels is > 0 ? track.Channels : null,
        };
        return new AudioPreferenceUpdate
        {
            AudioTrackIndex = ordinal,
            AudioLanguage = ServerLanguageTag(track.Language),
            TrackSignature = signature.Language is null && signature.Title is null && signature.EmbeddedTitle is null
                && signature.Codec is null && signature.Layout is null && signature.Channels is null ? null : signature,
        };
    }

    public static SubtitlePreferenceUpdate Subtitle(FileVersion version, int selectionIndex)
    {
        if (selectionIndex == -1) return SubtitleOff();

        var tracks = version.SubtitleTracks!;
        var ordinal = Bale.Core.Detail.PlaybackFormatting.CombinedSubtitleSelectionIndexes(tracks).IndexOf(selectionIndex);
        var track = tracks[ordinal];
        return new SubtitlePreferenceUpdate
        {
            SubtitleLanguage = ServerLanguageTag(track.Language) ?? string.Empty,
            SubtitleTrackIndex = selectionIndex,
            SubtitleMode = "always",
            TrackSignature = new SubtitleTrackSignature
            {
                Source = track.External == true ? "external" : "embedded",
                Language = Clean(track.Language),
                Codec = Clean(track.Codec),
                Label = Clean(track.Title),
                Forced = track.Forced == true,
                HearingImpaired = track.HearingImpaired == true || HearingImpairedTitle().IsMatch(track.Title ?? string.Empty),
            },
        };
    }

    public static SubtitlePreferenceUpdate SubtitleOff() =>
        new() { SubtitleLanguage = string.Empty, SubtitleTrackIndex = -1, SubtitleMode = "off" };

    public static int? ResolveAudioOrdinal(AudioPreferenceUpdate choice, IReadOnlyList<AudioTrack> tracks)
    {
        var all = Enumerable.Range(0, tracks.Count).ToList();
        var decodable = all.Where(i => Clean(tracks[i].Codec) is { } codec
            && !codec.Equals("unknown", StringComparison.OrdinalIgnoreCase)).ToList();
        var pool = decodable.Count > 0 ? decodable : all;
        if (choice.TrackSignature is { } signature)
        {
            var matched = pool.Where(i => MatchesAudioSignature(tracks[i], signature))
                .OrderBy(i => AudioLanguageRank(tracks[i].Language, signature.Language)).Select(i => (int?)i).FirstOrDefault();
            if (matched is not null) return matched;
        }

        if (choice.AudioLanguage is not { } language) return null;
        if (choice.AudioTrackIndex is >= 0 and var ordinal && ordinal < tracks.Count
            && pool.Contains((int)ordinal) && AudioLanguageRank(tracks[(int)ordinal].Language, language) >= 0) return (int)ordinal;
        return pool.Where(i => AudioLanguageRank(tracks[i].Language, language) >= 0)
            .OrderBy(i => AudioLanguageRank(tracks[i].Language, language)).Select(i => (int?)i).FirstOrDefault();
    }

    private static bool MatchesAudioSignature(AudioTrack track, AudioTrackSignature signature)
    {
        var language = Bale.Core.Detail.PlaybackFormatting.SubtitleLanguageKey(track.Language);
        if (language != Bale.Core.Detail.PlaybackFormatting.SubtitleLanguageKey(signature.Language)) return false;
        var hasOtherFields = signature.Title is not null || signature.EmbeddedTitle is not null
            || signature.Codec is not null || signature.Layout is not null || signature.Channels is not null;
        if (!hasOtherFields && (language is null || signature.Language is null)) return false;
        return SameText(track.Title, signature.Title) && SameText(track.EmbeddedTitle, signature.EmbeddedTitle)
            && SameText(track.Codec, signature.Codec) && SameText(track.Layout, signature.Layout)
            && (track.Channels ?? 0) == (signature.Channels ?? 0);
    }

    private static int AudioLanguageRank(string? candidate, string? preferred)
    {
        var a = ComparableLanguageTag(candidate);
        var b = ComparableLanguageTag(preferred);
        if (a is null || b is null) return -1;
        if (a == b) return 0;
        if (a.Split('-')[0] != b.Split('-')[0]) return -1;
        return a.Contains('-') ? 2 : 1;
    }

    private static string? ComparableLanguageTag(string? value)
    {
        var tag = Clean(value)?.ToLowerInvariant().Replace('_', '-');
        if (tag is null || Bale.Core.Detail.PlaybackFormatting.SubtitleLanguageKey(tag.Split('-')[0]) is not { } primary) return null;
        var separator = tag.IndexOf('-');
        return separator < 0 ? primary : primary + tag[separator..];
    }

    private static bool SameText(string? a, string? b) =>
        string.Equals(Clean(a) ?? string.Empty, Clean(b) ?? string.Empty, StringComparison.OrdinalIgnoreCase);

    private static string? ServerLanguageTag(string? language)
    {
        var value = Clean(language);
        if (value is null || value.Equals("und", StringComparison.OrdinalIgnoreCase)) return null;
        if (LanguageTag().IsMatch(value)) return value;
        return CultureInfo.GetCultures(CultureTypes.NeutralCultures)
            .FirstOrDefault(culture => culture.EnglishName.Equals(value, StringComparison.OrdinalIgnoreCase))?.Name;
    }

    private static string? Clean(string? text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();

    [GeneratedRegex("^[A-Za-z]{2,3}(?:[-_][0-9A-Za-z]{1,8})*$", RegexOptions.CultureInvariant)]
    private static partial Regex LanguageTag();

    [GeneratedRegex(@"(^|[^a-z0-9])(cc|sdh)([^a-z0-9]|$)|closed caption|hearing[ -]impaired", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex HearingImpairedTitle();
}

/// <summary>The write as C# had it: the generated client's body of one of the two kinds.</summary>
internal sealed record ReferenceTrackWrite(string OwnerId, AudioPreferenceUpdate? Audio = null, SubtitlePreferenceUpdate? Subtitle = null)
{
    public PlayerTrackKind Kind => Audio is null ? PlayerTrackKind.Subtitle : PlayerTrackKind.Audio;
}

internal sealed record ReferenceTrackPlayed(PlayerTrackKind Kind, ReferenceTrackWrite? Write);

internal sealed class ReferencePlayerTrackPreferences
{
    private PlayerTrackPick? _audio;
    private PlayerTrackPick? _subtitle;

    public bool Waiting => _audio is not null || _subtitle is not null;

    public void Picked(PlayerTrackPick pick)
    {
        ArgumentNullException.ThrowIfNull(pick);
        if (pick.Kind == PlayerTrackKind.Audio) _audio = pick;
        else _subtitle = pick;
    }

    public void Refused(PlayerTrackPick pick)
    {
        if (ReferenceEquals(_audio, pick)) _audio = null;
        if (ReferenceEquals(_subtitle, pick)) _subtitle = null;
    }

    public void Clear()
    {
        _audio = null;
        _subtitle = null;
    }

    public IReadOnlyList<ReferenceTrackPlayed> Settle(ItemDetail detail, PlaybackPlan plan, string? requestedFileId)
    {
        ArgumentNullException.ThrowIfNull(detail);
        ArgumentNullException.ThrowIfNull(plan);
        var played = new List<ReferenceTrackPlayed>(2);
        foreach (var pick in new[] { _audio, _subtitle })
        {
            if (pick is null || !Plays(pick, plan, requestedFileId)) continue;
            if (pick.Kind == PlayerTrackKind.Audio) _audio = null;
            else _subtitle = null;
            played.Add(new(pick.Kind, WriteFor(detail, plan, pick, requestedFileId)));
        }
        return played;
    }

    public static bool Plays(PlayerTrackPick pick, PlaybackPlan plan, string? requestedFileId)
    {
        ArgumentNullException.ThrowIfNull(pick);
        ArgumentNullException.ThrowIfNull(plan);
        if (pick.IsOff) return !Names(plan.SelectedTracks?.Subtitle);
        if (PlayingFileId(plan, requestedFileId) != pick.FileId) return false;
        var selected = pick.Kind == PlayerTrackKind.Audio ? plan.SelectedTracks?.Audio : plan.SelectedTracks?.Subtitle;
        if (selected is null || !Names(selected)) return false;
        return string.IsNullOrEmpty(selected.Id) ? selected.Index == pick.Index : selected.Id == pick.TrackId;
    }

    public static ReferenceTrackWrite? WriteFor(ItemDetail detail, PlaybackPlan plan, PlayerTrackPick pick, string? requestedFileId)
    {
        ArgumentNullException.ThrowIfNull(detail);
        ArgumentNullException.ThrowIfNull(plan);
        ArgumentNullException.ThrowIfNull(pick);
        if (OwnerId(detail) is not { } owner) return null;
        if (pick.IsOff) return new(owner, Subtitle: ReferencePlaybackTrackChoices.SubtitleOff());
        var fileId = PlayingFileId(plan, requestedFileId);
        if (detail.Versions.FirstOrDefault(version => version.FileId == fileId) is not { } version) return null;
        if (pick.Kind == PlayerTrackKind.Audio)
        {
            return pick.Index >= 0 && pick.Index < (version.AudioTracks?.Count ?? 0)
                ? new(owner, Audio: ReferencePlaybackTrackChoices.Audio(version, pick.Index)) : null;
        }

        var tracks = version.SubtitleTracks ?? [];
        var ordinal = PlayingSubtitleOrdinal(plan, tracks);
        return ordinal < 0 ? null : new(owner,
            Subtitle: ReferencePlaybackTrackChoices.Subtitle(version, Bale.Core.Detail.PlaybackFormatting.CombinedSubtitleSelectionIndexes(tracks)[ordinal]));
    }

    public static string? OwnerId(ItemDetail detail)
    {
        ArgumentNullException.ThrowIfNull(detail);
        if (detail.Type == "episode") return string.IsNullOrWhiteSpace(detail.SeriesId) ? null : detail.SeriesId;
        if (detail.Type != "movie") return null;
        var owner = ReferencePlaybackTrackChoices.OwnerId(detail);
        return string.IsNullOrWhiteSpace(owner) ? null : owner;
    }

    public static PlayerTrackChoiceReturn ChoiceReturnWith(PlayerTrackChoiceReturn? pending, ReferenceTrackWrite write)
    {
        ArgumentNullException.ThrowIfNull(write);
        var audio = write.Kind == PlayerTrackKind.Audio;
        return pending is not null && pending.OwnerId == write.OwnerId
            ? pending with { Audio = pending.Audio || audio, Subtitle = pending.Subtitle || !audio }
            : new(write.OwnerId, audio, !audio);
    }

    private static int PlayingSubtitleOrdinal(PlaybackPlan plan, IReadOnlyList<VersionSubtitleTrack> tracks)
    {
        if (InventoryEntry(plan) is not { } entry) return -1;
        var source = entry.Source?.Trim().ToLowerInvariant();
        if (source == "embedded")
        {
            if (entry.StreamIndex is not { } stream) return -1;
            for (var i = 0; i < tracks.Count; i++)
            {
                if (tracks[i].External != true && (tracks[i].Index ?? 0) == stream) return i;
            }
            return -1;
        }

        if (source != "external" || entry.CombinedIndex is not { } position || position < 0) return -1;
        var externals = Enumerable.Range(0, tracks.Count).Where(i => tracks[i].External == true).ToList();
        if (position >= externals.Count) return -1;
        var ordinal = externals[(int)position];
        var track = tracks[ordinal];
        return Bale.Core.Detail.PlaybackFormatting.SubtitleLanguageKey(track.Language) == Bale.Core.Detail.PlaybackFormatting.SubtitleLanguageKey(entry.Language)
            && string.Equals(track.Codec?.Trim(), entry.Codec?.Trim(), StringComparison.OrdinalIgnoreCase) ? ordinal : -1;
    }

    private static SubtitleInventoryItem? InventoryEntry(PlaybackPlan plan)
    {
        if (plan.SelectedTracks?.Subtitle is not { } selected || plan.Subtitle?.Inventory is not { } inventory) return null;
        foreach (var entry in inventory)
        {
            if (entry is null) continue;
            if (!string.IsNullOrEmpty(selected.Id) && !string.IsNullOrEmpty(entry.TrackId))
            {
                if (selected.Id == entry.TrackId) return entry;
            }
            else if (selected.Index is { } index && entry.CombinedIndex == index) return entry;
        }
        return null;
    }

    private static bool Names(TrackIdentity? track) => track is not null && (!string.IsNullOrEmpty(track.Id) || track.Index is >= 0);

    private static string? PlayingFileId(PlaybackPlan plan, string? requestedFileId) =>
        NonBlank(plan.Source?.MediaFileId) ?? NonBlank(plan.EffectiveMediaFileId) ?? NonBlank(requestedFileId);

    private static string? NonBlank(string? value) => string.IsNullOrWhiteSpace(value) ? null : value;
}
