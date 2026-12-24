using System.Text.Json.Serialization;
using Bale.Core.Native;
using Bale.Core.Api.Models;

namespace Bale.Core.Detail;

/// <summary>Inputs to the official subtitle Auto preview; absence of this context means resolution is unknown.</summary>
public sealed record SubtitleAutoContext(string? PreferredLanguage, string? Mode = null, bool ShowForced = false,
    string? AudioLanguage = null, [property: JsonIgnore] WatchSubtitleSignature? TrackSignature = null);

public static partial class PlaybackFormatting
{
    /// <summary>
    /// AutoSubtitleResolver.kt's catalog-only preview, including remembered series choices. Every branch ranks
    /// only tracks the server can show (Android 461240c6d): an unplayable track is never picked, not even as the
    /// only track or the series choice.
    /// </summary>
    internal static int? AutoResolvedSubtitleOrdinal(IReadOnlyList<VersionSubtitleTrack> tracks, SubtitleAutoContext context) =>
        BaleCoreDetailLabels.AutoSubtitle(tracks, context)?.Ordinal;

    /// <summary>
    /// DetailPlaybackFormatting.swift subtitleIndexAfterVersionPick (Apple 417508d9; owner, 2026-11-18, a deliberate
    /// deviation from Android's onVersionSelected, which clears the pick): the subtitle to keep when a Version or
    /// Edition pick moves the page from <paramref name="previous"/> to <paramref name="next"/>. Auto (null) and Off
    /// (-1) carry over, and so does any pick when the file stays. A track index names a stream of one file, so a
    /// picked track becomes the next file's track in the same language with the same forced and SDH flags, the same
    /// full tag (zh-Hant) before the same primary language, preferring the same title, then the same format; with none, Auto. A track
    /// tagged "und" or untagged identifies no track. Every stored Bale pick is the viewer's own (Auto is never
    /// seeded with an index), so Apple's reseed-from-preference branch for unpicked seeds has no counterpart here.
    /// Implemented in Rust (native/bale-core/src/formatting/auto_subtitle.rs), like the Auto preview.
    /// </summary>
    public static int? SubtitleIndexAfterVersionPick(int? index, FileVersion? previous, FileVersion? next) =>
        index is >= 0 and var picked ? BaleCoreDetailLabels.SubtitleAfterVersionPick(picked, previous, next) : index;

    /// <summary>
    /// The comparable primary language: lower-cased, region dropped, ISO 639-2 folded to 639-1; null
    /// for missing, blank or "und". Implemented in Rust (native/bale-core/src/language.rs, with the
    /// SubtitleLanguage.kt alias table).
    /// </summary>
    internal static string? SubtitleLanguageKey(string? value) =>
        BaleCoreNative.Call("language.subtitle_language_key", value, BaleCoreJson.Default.String, BaleCoreJson.Default.String);
}
