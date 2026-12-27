// The C# originals, before the Rust port (docs/rust-port.md slice 26), for differential tests only.
using System.Text.RegularExpressions;
using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference.DetailLabels;

/// <summary>Inputs to the official subtitle Auto preview; absence of this context means resolution is unknown.</summary>
internal sealed record SubtitleAutoContext(string? PreferredLanguage, string? Mode = null, bool ShowForced = false,
    string? AudioLanguage = null, WatchSubtitleSignature? TrackSignature = null)
{
    /// <summary>The viewer's own settings, all that is left of it in the app.</summary>
    public static implicit operator SubtitleAutoContext?(Core.Detail.SubtitleAutoContext? viewer) =>
        viewer is null ? null : new(viewer.PreferredLanguage, viewer.Mode, viewer.ShowForced);
}

internal static partial class PlaybackFormatting
{
    /// <summary>
    /// AutoSubtitleResolver.kt's catalog-only preview, including remembered series choices. Every branch ranks
    /// only tracks the server can show (Android 461240c6d): an unplayable track is never picked, not even as the
    /// only track or the series choice.
    /// </summary>
    internal static int? AutoResolvedSubtitleOrdinal(IReadOnlyList<VersionSubtitleTrack> tracks, SubtitleAutoContext context)
    {
        if (tracks.Count == 0) return null;
        var mode = NonEmpty(context.Mode)?.ToLowerInvariant() ?? "auto";
        var audioLanguage = SubtitleLanguageKey(context.AudioLanguage);
        if (mode == "off")
        {
            return context.ShowForced && audioLanguage is not null ? BestForced(context.AudioLanguage) : null;
        }

        var signature = context.TrackSignature;
        if (signature is not null)
        {
            var remembered = Enumerable.Range(0, tracks.Count)
                .Where(i => !IsUnplayableSubtitle(tracks[i]) && MatchesSignature(tracks[i], signature)).ToList();
            if (remembered.Count > 0) return remembered.OrderBy(i => !SameVariant(tracks[i].Language, signature.Language)).First();
        }

        if (context.PreferredLanguage is not null && string.IsNullOrWhiteSpace(context.PreferredLanguage)) return null;
        var targetLanguage = SubtitleLanguageKey(context.PreferredLanguage);
        if (targetLanguage is null) return mode == "always" ? Best(null, signature) : null;
        if (mode == "auto" && audioLanguage == targetLanguage)
        {
            return context.ShowForced ? BestForced(context.PreferredLanguage) : null;
        }

        return Best(context.PreferredLanguage, signature) ?? (context.ShowForced ? BestForced(null) : null);

        int? Best(string? language, WatchSubtitleSignature? remembered) =>
            Order(Enumerable.Range(0, tracks.Count).Where(i => Speaks(tracks[i], language)), remembered, language).FirstOrDefault();

        int? BestForced(string? language) =>
            Order(Enumerable.Range(0, tracks.Count).Where(i => tracks[i].Forced == true && Speaks(tracks[i], language)), null, language).FirstOrDefault();

        static bool Speaks(VersionSubtitleTrack track, string? language) =>
            language is null || SubtitleLanguageKey(track.Language) == SubtitleLanguageKey(language);

        IEnumerable<int?> Order(IEnumerable<int> candidates, WatchSubtitleSignature? remembered, string? language) => candidates
            .Where(i => !IsUnplayableSubtitle(tracks[i]))
            .OrderByDescending(i => remembered is null ? 0 : SignatureScore(tracks[i], remembered))
            .ThenBy(i => NeedsBurnIn(tracks[i]))
            .ThenBy(i => tracks[i].Forced == true)
            .ThenBy(i => IsHearingImpaired(tracks[i]))
            // Changed with the Rust rule (2026-12-26, Android 2d86ddd4d): the wanted regional variant before another one.
            .ThenBy(i => !SameVariant(tracks[i].Language, language))
            .ThenBy(i => tracks[i].External == true)
            .Select(i => (int?)i);
    }

    /// <summary>SubtitleLanguage.kt isSameLanguageVariant: "pt-BR", "pt_br" and "por-BR"; a Chinese region is the script it writes.</summary>
    private static bool SameVariant(string? first, string? second) => Variant(first) is { } variant && variant == Variant(second);

    private static string? Variant(string? language)
    {
        if (SubtitleLanguageKey(language) is not { } primary) return null;
        var subtags = language!.Trim().ToLowerInvariant().Split('-', '_')[1..];
        if (primary == "zh" && subtags.FirstOrDefault(subtag => subtag is "hans" or "hant" or "cn" or "sg" or "tw" or "hk" or "mo") is { } writes)
            subtags = [writes is "hans" or "cn" or "sg" ? "hans" : "hant"];
        return string.Join('-', [primary, .. subtags]);
    }

    private static bool NeedsBurnIn(VersionSubtitleTrack track)
    {
        var token = string.Concat((track.Codec ?? string.Empty).Where(char.IsLetterOrDigit)).ToLowerInvariant();
        if (token.Contains("pgs")) return track.External == true;
        return token.Contains("vobsub") || token.Contains("dvdsubtitle") || token.Contains("dvbsub");
    }

    // The resolver honors the explicit flag too; the rendered badge uses the title only, as in TvPlaybackFormatting.kt.
    internal static bool IsHearingImpaired(VersionSubtitleTrack track) => track.HearingImpaired == true || LabelIndicatesHearingImpaired(track.Title);

    private static bool MatchesSignature(VersionSubtitleTrack track, WatchSubtitleSignature signature) =>
        Normalize(signature.Source) == (track.External == true ? "external" : "embedded")
        && (Normalize(signature.Language) == Normalize(track.Language)
            || SubtitleLanguageKey(signature.Language) is { } language && language == SubtitleLanguageKey(track.Language))
        && Normalize(signature.Codec) == Normalize(track.Codec)
        && (Normalize(signature.Label).Length == 0 || Normalize(signature.Label) == Normalize(track.Title))
        && (signature.Forced == true) == (track.Forced == true)
        && (signature.HearingImpaired == true) == IsHearingImpaired(track);

    private static int SignatureScore(VersionSubtitleTrack track, WatchSubtitleSignature signature) =>
        (Normalize(signature.Source) == (track.External == true ? "external" : "embedded") ? 4 : 0)
        + ((signature.Forced == true) == (track.Forced == true) ? 2 : 0)
        + ((signature.HearingImpaired == true) == IsHearingImpaired(track) ? 2 : 0)
        + (Normalize(signature.Codec) == Normalize(track.Codec) ? 1 : 0)
        + (Normalize(signature.Label) == Normalize(track.Title) ? 1 : 0);

    private static string Normalize(string? value) => value?.Trim().ToLowerInvariant() ?? string.Empty;

    /// <summary>
    /// The comparable primary language: lower-cased, region dropped, ISO 639-2 folded to 639-1; null
    /// for missing, blank or "und". Implemented in Rust (native/bale-core/src/language.rs, with the
    /// SubtitleLanguage.kt alias table).
    /// </summary>
    internal static string? SubtitleLanguageKey(string? value) =>
        SubtitleLanguage.Key(value);
}
