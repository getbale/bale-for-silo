// The C# originals of native/bale-core/src/title_choice.rs (docs/rust-port.md, step 4c), for differential tests only.
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using AudioPassthroughCapabilities = Bale.Core.Detail.AudioPassthroughCapabilities;

namespace Bale.Core.Tests.Reference.DetailLabels;

/// <summary>A null choice means reset to Auto; a null overlay means use the server's answer.</summary>
internal sealed record PendingSeriesAudioChoice(AudioPreferenceUpdate? Choice);

/// <summary>
/// Page-owned choices, keyed to the playable item, never its series/season container; the series' next-up episode
/// uses exactly the same rules against the focused episode's identity. A Version or Edition pick carries the tracks
/// as Apple TV does (TVItemDetailView.swift selectVersion / selectEdition, Apple 417508d9; owner, 2026-11-18), not
/// as Android's onVersionSelected, which clears both.
/// </summary>
internal sealed class PlaybackSelectionState
{
    private readonly Dictionary<string, (PlaybackSelection Selection, string? TrackFileId)> _items = new();
    private readonly Dictionary<string, PickedAudioChoice> _audioChoices = new();

    private sealed record PickedAudioChoice(string ContentId, long?[] EffectiveAudio, PendingSeriesAudioChoice Pending);

    /// <summary>
    /// TvItemDetailViewModel.kt / shared/src/commonMain/kotlin/org/siloserver/silo/model/playback/PickedSeriesChoiceBaseline.kt:
    /// keep a page pick/reset over stale details after its write lands, until that same item answers differently.
    /// Another episode's different file ordinals do not supersede the choice.
    /// </summary>
    public PendingSeriesAudioChoice? PendingAudioChoiceFor(ItemDetail? detail)
    {
        if (detail is null || !_audioChoices.TryGetValue(ReferencePlaybackTrackChoices.OwnerId(detail), out var picked)) return null;
        return detail.ContentId == picked.ContentId
            && !detail.Versions.Select(version => version.EffectiveAudioTrackIndex).SequenceEqual(picked.EffectiveAudio)
            ? null : picked.Pending;
    }

    /// <summary>
    /// A player saved a track picked in it as this page's series or movie preference: the page's picks of those kinds go back
    /// to Auto. Version and Edition picks, and picks of the other kind, stay.
    /// </summary>
    public void ForgetTrackPicks(PlayerTrackChoiceReturn saved)
    {
        foreach (var (contentId, (selection, trackFileId)) in _items.ToList())
        {
            _items[contentId] = (selection with
            {
                AudioIndex = saved.Audio ? null : selection.AudioIndex,
                SubtitleIndex = saved.Subtitle ? null : selection.SubtitleIndex,
            }, trackFileId);
        }

        if (saved.Audio) _audioChoices.Remove(saved.OwnerId);
    }

    public PlaybackSelection For(ItemDetail? detail)
    {
        if (detail is null) return PlaybackSelection.Auto;
        var (selection, trackFileId) = _items.GetValueOrDefault(detail.ContentId, (PlaybackSelection.Auto, null));
        if (selection.FileId is not null && !detail.Versions.Any(version => version.FileId == selection.FileId))
        {
            selection = PlaybackSelection.Auto with { EditionId = selection.EditionId };
        }

        if (selection.EditionId is { } edition
            && !PlaybackEditions.For(detail.Versions, detail.PlaybackVariants).Any(candidate => candidate.Id == edition))
        {
            selection = selection with { EditionId = null };
        }

        var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
        if (trackFileId != version?.FileId) selection = selection with { AudioIndex = null, SubtitleIndex = null };
        if (selection.AudioIndex is { } audio && (audio < 0 || audio >= (version?.AudioTracks?.Count ?? 0)))
        {
            selection = selection with { AudioIndex = null };
        }

        if (selection.SubtitleIndex is >= 0 and var subtitle
            && !PlaybackFormatting.CombinedSubtitleSelectionIndexes(version?.SubtitleTracks ?? []).Contains(subtitle))
        {
            selection = selection with { SubtitleIndex = null };
        }

        _items[detail.ContentId] = (selection, version?.FileId);
        return selection;
    }

    public PlaybackSelection Select(ItemDetail detail, PlaybackSelectorKind kind, PlaybackSelectorOption option)
    {
        var current = For(detail);
        var shown = PlaybackFormatting.SelectDisplayVersion(detail, current);
        var selected = kind switch
        {
            // TvItemDetailViewModel.onEditionSelected: picking an edition puts Version back on Auto inside it.
            PlaybackSelectorKind.Edition => CarryTracks(new PlaybackSelection(EditionId: option.EditionId), keepsAudio: false),
            // A Version pick keeps the edition.
            PlaybackSelectorKind.Version => CarryTracks(new PlaybackSelection(option.FileId, EditionId: current.EditionId), keepsAudio: true),
            PlaybackSelectorKind.Audio => current with { AudioIndex = option.TrackIndex },
            _ => current with { SubtitleIndex = option.TrackIndex },
        };
        var version = PlaybackFormatting.SelectDisplayVersion(detail, selected);
        if (kind == PlaybackSelectorKind.Audio && detail.Type is "movie" or "episode" && version is not null
            && (selected.AudioIndex is null || selected.AudioIndex >= 0 && selected.AudioIndex < (version.AudioTracks?.Count ?? 0)))
        {
            var choice = selected.AudioIndex is { } ordinal ? ReferencePlaybackTrackChoices.Audio(version, ordinal) : null;
            _audioChoices[ReferencePlaybackTrackChoices.OwnerId(detail)] = new(detail.ContentId,
                detail.Versions.Select(file => file.EffectiveAudioTrackIndex).ToArray(), new(choice));
        }

        _items[detail.ContentId] = (selected, version?.FileId);
        return For(detail);

        // TVItemDetailView.swift: a Version pick keeps the audio ordinal while the new file has that many tracks
        // (For drops it otherwise); an Edition pick that changes the file drops it, and one that keeps the file keeps
        // both picks. The subtitle moves to the new file's matching track (SubtitleIndexAfterVersionPick).
        PlaybackSelection CarryTracks(PlaybackSelection picked, bool keepsAudio)
        {
            var next = PlaybackFormatting.SelectDisplayVersion(detail, picked);
            if (next?.FileId == shown?.FileId) return picked with { AudioIndex = current.AudioIndex, SubtitleIndex = current.SubtitleIndex };
            return picked with
            {
                AudioIndex = keepsAudio ? current.AudioIndex : null,
                SubtitleIndex = PlaybackFormatting.SubtitleIndexAfterVersionPick(current.SubtitleIndex, shown, next),
            };
        }
    }
}

/// <summary>Catalog-only TV Auto policy; explicit per-play picks remain the caller's responsibility.</summary>
internal static class PlaybackAudioSelection
{
    /// <summary>
    /// androidTvApp/src/androidMain/kotlin/org/siloserver/silo/tv/ui/screens/detail/TvItemDetailViewModel.kt:
    /// a series choice (including an unsent pick/reset) outranks the device's language/capability policy.
    /// </summary>
    public static int? AutomaticAudioOrdinal(FileVersion? version, string? preferredAudioLanguage,
        ClientAudioCapabilities? capabilities, PendingSeriesAudioChoice? pendingChoice = null)
    {
        if (version is null) return null;
        var tracks = version.AudioTracks ?? [];
        var effective = pendingChoice is null ? version.EffectiveAudioTrackIndex
            : pendingChoice.Choice is { } choice ? ReferencePlaybackTrackChoices.ResolveAudioOrdinal(choice, tracks) : null;
        if (effective is >= 0 && effective < tracks.Count) return (int)effective;
        return capabilities is null ? null : SelectBestCompatibleAudioTrackOrdinal(tracks, preferredAudioLanguage, capabilities);
    }

    /// <summary>
    /// android-shared/src/androidMain/kotlin/org/siloserver/silo/common/player/TrackSelectionPresets.kt:
    /// language first (preferred, then English), main mix before commentary, then compatible quality.
    /// If that language needs adaptation it still wins over another language's directly playable track.
    /// </summary>
    public static int? SelectBestCompatibleAudioTrackOrdinal(IReadOnlyList<AudioTrack> tracks,
        string? preferredAudioLanguage, ClientAudioCapabilities capabilities)
    {
        var candidates = Enumerable.Range(0, tracks.Count).ToList();
        var languages = new[] { PlaybackFormatting.SubtitleLanguageKey(preferredAudioLanguage), "en" }
            .OfType<string>().Distinct();
        foreach (var language in languages)
        {
            var tier = MainMixes(candidates.Where(i => PlaybackFormatting.SubtitleLanguageKey(tracks[i].Language) == language));
            if (tier.Count > 0) return Best(tier.Where(i => IsDirectlyCompatible(tracks[i], capabilities))) ?? Best(tier);
        }

        var mainMixes = MainMixes(candidates);
        var compatible = mainMixes.Where(i => IsDirectlyCompatible(tracks[i], capabilities)).ToList();
        return Best(compatible.Where(i => tracks[i].Default == true)) ?? Best(compatible)
            ?? Best(mainMixes.Where(i => tracks[i].Default == true)) ?? Best(mainMixes);

        List<int> MainMixes(IEnumerable<int> pool)
        {
            var all = pool.ToList();
            var main = all.Where(i => !LooksLikeCommentary(tracks[i].Title)).ToList();
            return main.Count > 0 ? main : all;
        }

        int? Best(IEnumerable<int> pool) => pool.OrderByDescending(i => QualityRank(tracks[i].Codec))
            .ThenByDescending(i => tracks[i].Channels ?? 0).ThenByDescending(i => tracks[i].Bitrate ?? 0)
            .ThenByDescending(i => tracks[i].Default == true).ThenBy(i => i).Select(i => (int?)i).FirstOrDefault();
    }

    private static bool IsDirectlyCompatible(AudioTrack track, ClientAudioCapabilities capabilities)
    {
        var codec = PreferenceCodec(track.Codec);
        if (codec is null) return false;
        // TrackSelectionPresets.kt treats AAC as the guaranteed decoder. Decode support is independent
        // of the sink's encoded channel limits: a native decoder can output/downmix to PCM instead.
        if (codec == "aac" || capabilities.DecodeCodecs.Any(value => PreferenceCodec(value) == codec)) return true;
        if (capabilities.Passthrough is not { } passthrough) return false;
        var candidates = codec switch
        {
            "eac3_joc" => new[] { "eac3_joc", "eac3" },
            "dts_hd" => new[] { "dts_hd", "dts" },
            _ => new[] { codec },
        };
        return candidates.Any(candidate => SinkCanPassthrough(candidate, track.Channels ?? 0, passthrough));
    }

    private static bool SinkCanPassthrough(string codec, long channels, AudioPassthroughCapabilities capabilities)
    {
        if (!capabilities.Codecs.Contains(codec)) return false;
        if (channels <= 0) return true;
        var counts = capabilities.Entries?.FirstOrDefault(entry => entry.Codec == codec)?.ChannelCounts;
        if (counts is not { Count: > 0 }) return channels <= capabilities.MaxChannels;
        if (counts.Any(count => count == channels)) return true;
        // android-shared/src/androidMain/kotlin/org/siloserver/silo/common/player/PlaybackCapabilityDetector.kt:
        // only 2/6/8 were probed; an absent one is refused, other counts use THIS codec's maximum.
        return channels is not (2 or 6 or 8) && channels <= counts.Max();
    }

    private static string? PreferenceCodec(string? raw)
    {
        var token = string.Concat((raw?.Split('/')[^1] ?? string.Empty).ToLowerInvariant().Where(char.IsLetterOrDigit));
        // TrackSelectionPresets.kt's audioPreferenceCodec, then video/MountedAudioMatching.kt's
        // canonicalAudioCodecFamily; preserve JOC/DTS-HD quality tiers before folding codec families.
        return token switch
        {
            "" => null,
            var value when value.Contains("truehd") || value == "mlp" => "truehd",
            var value when value.Contains("eac3joc") || value.Contains("ec3joc") => "eac3_joc",
            var value when value.Contains("dtshd") || value.Contains("dtsma") || value.Contains("dtshra") => "dts_hd",
            var value when value.StartsWith("ec3", StringComparison.Ordinal) || value.StartsWith("eac3", StringComparison.Ordinal) || value == "ddp" => "eac3",
            var value when value.StartsWith("ac3", StringComparison.Ordinal) => "ac3",
            var value when value.StartsWith("ac4", StringComparison.Ordinal) => "ac4",
            var value when value.StartsWith("mp4a", StringComparison.Ordinal) || value is "aac" or "aacl" => "aac",
            var value when value.StartsWith("vnddts", StringComparison.Ordinal) || value.StartsWith("dts", StringComparison.Ordinal) || value == "dca" => "dts",
            var value when value.StartsWith("flac", StringComparison.Ordinal) => "flac",
            var value when value.StartsWith("opus", StringComparison.Ordinal) => "opus",
            var value when value.StartsWith("vorbis", StringComparison.Ordinal) => "vorbis",
            var value when value.StartsWith("mpeg", StringComparison.Ordinal) || value is "mp3" or "mp2" => "mp3",
            var value when value.StartsWith("pcm", StringComparison.Ordinal) || value.StartsWith("raw", StringComparison.Ordinal) => "pcm",
            _ => token,
        };
    }

    private static int QualityRank(string? codec) => PreferenceCodec(codec) switch
    {
        "truehd" => 1000, "eac3_joc" => 950, "eac3" => 900, "dts_hd" => 850, "flac" => 825,
        "ac4" => 800, "dts" => 700, "ac3" => 650, "aac" => 500, "opus" => 450,
        "vorbis" => 400, "mp3" => 300, "pcm" => 250, _ => 0,
    };

    private static bool LooksLikeCommentary(string? title) => title is not null
        && new[] { "commentary", "description", "descriptive", "director", "isolated score" }
            .Any(token => title.Contains(token, StringComparison.OrdinalIgnoreCase));
}

/// <summary>
/// The tracks a start sends: the page's own picks, and for a subtitle on Auto the one its value shows. A V3 start without a
/// subtitle index means Off, so leaving it unresolved dropped a saved subtitle preference on every Up Next advance. Audio on
/// Auto stays omitted: the server resolves an omitted audio track from the saved preference.
/// </summary>
internal static class PlaybackLaunchTracks
{
    public static PlaybackSelection For(ItemDetail detail, PlaybackSelection selection, string? preferredAudioLanguage,
        ClientAudioCapabilities? capabilities, SubtitleAutoContext? profileSubtitles, PendingSeriesAudioChoice? pendingAudio = null)
    {
        var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, preferredAudioLanguage, capabilities, pendingAudio);
        return selection with
        {
            SubtitleIndex = PlaybackSummaryValues.SubtitleLaunchIndex(detail, selection.FileId, selection.AudioIndex,
                selection.SubtitleIndex, automaticAudioResolutionKnown: capabilities is not null,
                automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: profileSubtitles,
                selectedEditionId: selection.EditionId),
        };
    }

    /// <summary>DetailResume.kt: another edition or presentation has a different playback clock.</summary>
    public static double? StartOverrideFor(ItemDetail playable, PlaybackSelection? selection)
    {
        if (playable.LastFileId is null && playable.LastEditionKey is null) return null;
        var shown = PlaybackFormatting.SelectDisplayVersion(playable, selection ?? PlaybackSelection.Auto);
        if (shown is null) return null;
        var last = playable.LastFileId is { } id ? playable.Versions.FirstOrDefault(file => file.FileId == id) : null;
        if (last is not null && last.FileId != shown.FileId)
        {
            if ((last.PresentationPartIndex ?? 1) != (shown.PresentationPartIndex ?? 1)) return 0;
            if ((IsMultipart(last) || IsMultipart(shown)) && last.PresentationGroupKey != shown.PresentationGroupKey) return 0;
        }

        if (last is null && playable.LastEditionKey is null) return null;
        var savedKey = last is null ? playable.LastEditionKey : last.EditionKey;
        return PlaybackEditions.Key(savedKey) == PlaybackEditions.Key(shown.EditionKey) ? null : 0;

        static bool IsMultipart(FileVersion file) => file.PresentationPartTotal > 1 || file.PresentationPartIndex > 1;
    }
}

/// <summary>
/// Presentation retention from TvItemDetailScreen.kt. Series/seasons use only the identity-checked
/// Play episode's detail; the last settled values remain visible while that target or its rail loads.
/// </summary>
internal sealed class PlaybackSummaryState
{
    private string? _contentId;
    private PlaybackSummaryValues? _previous;

    public PlaybackSummaryValues Update(ItemDetail detail, string? nextUpTargetId = null,
        ItemDetail? nextUpPlaybackDetail = null, bool transitioning = false,
        string? selectedFileId = null, int? selectedAudioTrackIndex = null, int? selectedSubtitleTrackIndex = null,
        bool automaticAudioResolutionKnown = false, int? automaticAudioTrackOrdinal = null,
        SubtitleAutoContext? subtitleAutoContext = null, string? selectedEditionId = null)
    {
        if (_contentId != detail.ContentId)
        {
            _contentId = detail.ContentId;
            _previous = null;
        }

        var playbackDetail = detail.PlaysEpisodes
            ? nextUpTargetId is not null && nextUpPlaybackDetail?.ContentId == nextUpTargetId ? nextUpPlaybackDetail : null
            : detail;
        var resolved = PlaybackSummaryValues.For(playbackDetail, selectedFileId, selectedAudioTrackIndex, selectedSubtitleTrackIndex,
            automaticAudioResolutionKnown: automaticAudioResolutionKnown, automaticAudioTrackOrdinal: automaticAudioTrackOrdinal,
            subtitleAutoContext: subtitleAutoContext, selectedEditionId: selectedEditionId);
        if (detail.PlaysEpisodes && transitioning) return _previous ?? resolved;
        _previous = resolved;
        return resolved;
    }
}
