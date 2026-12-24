// What RustDetailPage and its entry held of the viewer's choice, and how they asked the C# rules, until the title's page in Rust
// took it over (docs/rust-port.md, step 4c). For differential tests only.
using System.Text.Json.Nodes;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference.DetailLabels;

/// <summary>What Auto goes by besides the display's match (<see cref="ReferenceDisplay"/>), once the viewer's settings are read.</summary>
internal sealed record ReferenceAutoTracks(string? AudioLanguage, SubtitleAutoContext? Subtitles, ClientAudioCapabilities Audio);

/// <summary>What a pick left to do.</summary>
/// <param name="Write">What the server is told, "owner_id", "kind" and "body"; null: nothing.</param>
/// <param name="IsReadAgain">The title was read again after that, since its effective tracks were others then.</param>
/// <param name="IsRefused">The file had no such track.</param>
internal sealed record ReferencePicked(JsonObject? Write, bool IsReadAgain, bool IsRefused)
{
    public static ReferencePicked Kept { get; } = new(null, false, false);
}

internal sealed class ReferencePageChoice
{
    private readonly PlaybackSelectionState _picks = new();
    private readonly PlaybackSummaryState _summary = new();

    public ReferenceAutoTracks? Auto { get; set; }

    public PlaybackSelection Picks(ItemDetail? playable) => _picks.For(playable);

    /// <param name="play">The episode Play plays.</param>
    /// <param name="playing">That episode's own title, once it is here.</param>
    public PlaybackSummaryValues Values(ItemDetail title, string? play, ItemDetail? playing, bool transitioning)
    {
        var playable = title.PlaysEpisodes ? playing : title;
        var picks = _picks.For(playable);
        var version = playable is null ? null : PlaybackFormatting.SelectDisplayVersion(playable, picks);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, Auto?.AudioLanguage, Auto?.Audio, _picks.PendingAudioChoiceFor(playable));
        return _summary.Update(title, play, playing, transitioning, picks.FileId, picks.AudioIndex, picks.SubtitleIndex,
            automaticAudioResolutionKnown: Auto is not null, automaticAudioTrackOrdinal: automaticAudio,
            subtitleAutoContext: Auto?.Subtitles, selectedEditionId: picks.EditionId);
    }

    public static string Line(PlaybackSummaryValues values) =>
        DetailsLine.Format(credit: null, values.EditorialAudio, values.EditorialSubtitles, values.EditorialQuality);

    /// <summary>The rows of a selector; null when it can't open.</summary>
    public IReadOnlyList<PlaybackSelectorOption>? Menu(PlaybackSelectorKind kind, ItemDetail playable)
    {
        var picks = _picks.For(playable);
        return PlaybackFormatting.SelectorIsInteractive(kind, playable, picks) ? PlaybackFormatting.SelectorOptions(kind, playable, picks) : null;
    }

    /// <summary>RustDetailPage.PlaybackActions: the selectors that can open, with the values the details line shows.</summary>
    public (PlaybackSelectorKind Kind, string Label, string? Value)[] Rows(ItemDetail title, ItemDetail? playable, PlaybackSummaryValues shown)
    {
        if (playable is null || !Playability.CanPlay(title.Type)) return [];
        (PlaybackSelectorKind Kind, string Label, string? Value)[] rows =
        [
            (PlaybackSelectorKind.Audio, "Audio", shown.Audio),
            (PlaybackSelectorKind.Subtitles, "Subtitles", shown.Subtitles),
            (PlaybackSelectorKind.Edition, "Edition", EditionLabel(playable)),
            (PlaybackSelectorKind.Version, "Version", shown.Version),
        ];
        return rows.Where(row => Menu(row.Kind, playable) is not null).ToArray();
    }

    public string? EditionLabel(ItemDetail playable) => PlaybackFormatting.SelectDisplayVersion(playable, _picks.For(playable)) is { } version
        ? PlaybackEditions.Current(PlaybackEditions.For(playable.Versions, playable.PlaybackVariants), version)?.Label : null;

    public PlaybackSelection Launch(ItemDetail playable) => PlaybackLaunchTracks.For(playable, _picks.For(playable),
        Auto?.AudioLanguage, Auto?.Audio, Auto?.Subtitles, _picks.PendingAudioChoiceFor(playable));

    public bool StartsOver(ItemDetail playable) => PlaybackLaunchTracks.StartOverrideFor(playable, _picks.For(playable)) is not null;

    /// <summary>OnOptionChosen, and what DetailFeed.SaveTrackChoiceAsync wrote.</summary>
    public ReferencePicked Pick(ItemDetail playable, PlaybackSelectorKind kind, PlaybackSelectorOption option)
    {
        var picks = _picks.Select(playable, kind, option);
        if (kind is PlaybackSelectorKind.Edition or PlaybackSelectorKind.Version
            || PlaybackFormatting.SelectDisplayVersion(playable, picks) is not { } version) return ReferencePicked.Kept;
        if (playable.Type is not ("movie" or "episode")) return new(null, IsReadAgain: true, IsRefused: false);
        var isAudio = kind == PlaybackSelectorKind.Audio;
        if (option.TrackIndex is { } track && !HasTrack(track)) return new(null, IsReadAgain: false, IsRefused: true);
        return new(new JsonObject
        {
            ["owner_id"] = ReferencePlaybackTrackChoices.OwnerId(playable),
            ["kind"] = isAudio ? "audio" : "subtitles",
            ["body"] = option.TrackIndex is { } picked ? JsonNode.Parse(isAudio
                ? TitleTestSupport.Json(ReferencePlaybackTrackChoices.Audio(version, picked))
                : TitleTestSupport.Json(ReferencePlaybackTrackChoices.Subtitle(version, picked))) : null,
        }, IsReadAgain: true, IsRefused: false);

        // What the original found out by an exception.
        bool HasTrack(int index) => isAudio ? index >= 0 && index < (version.AudioTracks?.Count ?? 0)
            : index == -1 || PlaybackFormatting.CombinedSubtitleSelectionIndexes(version.SubtitleTracks ?? []).Contains(index);
    }

    public void Saved(PlayerTrackChoiceReturn saved) => _picks.ForgetTrackPicks(saved);
}

/// <summary>What the page held of its titles, for the details line, the selectors and the player (TitlePage.cs).</summary>
internal sealed class ReferencePageRecords
{
    private ItemDetail[] _records = [];
    // Since they were read a title may have played, which moves where it resumes, and the viewer may have chosen other tracks.
    private bool _areOld;

    public ItemDetail? Of(string? id) => Array.Find(_records, record => record.ContentId == id);

    /// <summary>Attach, after a visit elsewhere that may have changed the title.</summary>
    public void AreOld() => _areOld = true;

    /// <summary>ReadToPlayAsync: null when a start reads the title.</summary>
    public ItemDetail? ToPlay(string id) => _areOld ? null : Of(id);

    /// <summary>
    /// The page uses the titles <paramref name="ids"/> now, and no others. After a Watched write the shown ones take only the
    /// watched state: tracks the viewer has chosen may be newer than what was read.
    /// </summary>
    public void Keep(IEnumerable<string> ids, ItemDetail[] read, bool isState)
    {
        ItemDetail Newest(string id)
        {
            var record = Of(id);
            var now = Array.Find(read, title => title.ContentId == id);
            if (now is null || !isState || record is null) return now ?? record!;
            var renewed = WithWatchedState(record, now);
            return _areOld ? WithTracks(renewed, now) : renewed;
        }
        _records = ids.Select(Newest).ToArray();
        if (isState) _areOld = false;
    }

    /// <summary>
    /// The server took the viewer's choice of a track, or a file is picked that the page didn't know yet, and
    /// <paramref name="read"/> is that title read after it.
    /// </summary>
    /// <param name="title">The page's own title.</param>
    /// <param name="withPosition">That one also takes where it resumes.</param>
    public void TakeTracks(ItemDetail read, string title, bool withPosition = false)
    {
        ItemDetail Newest(ItemDetail record)
        {
            if (record.ContentId != read.ContentId) return record;
            if (record.ContentId != title) return read;
            var newer = WithTracks(record, read);
            return withPosition ? newer with { PlaybackPositionSeconds = read.PlaybackPositionSeconds } : newer;
        }
        _records = _records.Select(Newest).ToArray();
        _areOld = false;
    }

    /// <summary>ItemDetail.WithWatchedState.</summary>
    private static ItemDetail WithWatchedState(ItemDetail title, ItemDetail read) => title with
    {
        Flags = title.Flags with { Played = read.Flags.Played },
        ResumeSeconds = read.ResumeSeconds,
        PlaybackPositionSeconds = read.PlaybackPositionSeconds,
        LastFileId = read.LastFileId,
        LastEditionKey = read.LastEditionKey,
    };

    /// <summary>ItemDetail.WithTracks. The generated client's lists, which the rules here read, go with the files.</summary>
    private static ItemDetail WithTracks(ItemDetail title, ItemDetail read) => title with
    {
        Files = read.Files,
        Versions = read.Versions,
        PlaybackVariants = read.PlaybackVariants,
        LastFileId = read.LastFileId,
        LastEditionKey = read.LastEditionKey,
        EffectiveSubtitleLanguage = read.EffectiveSubtitleLanguage,
        EffectiveSubtitleMode = read.EffectiveSubtitleMode,
        EffectiveShowForcedSubtitles = read.EffectiveShowForcedSubtitles,
        EffectiveSubtitleTrackSignature = read.EffectiveSubtitleTrackSignature,
    };
}
