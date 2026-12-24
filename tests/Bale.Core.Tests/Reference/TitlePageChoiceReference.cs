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
