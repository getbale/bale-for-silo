// The C# originals, before the Rust port (docs/rust-port.md slice 26), for differential tests only.
using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Current = Bale.Core.Detail.PlaybackFormatting;

namespace Bale.Core.Tests.Reference.DetailLabels;

/// <summary>The detail hero's read-only playback labels (TvPlaybackFormatting.kt).</summary>
internal static partial class PlaybackFormatting
{
    /// <summary>
    /// The file a detail page shows and Play starts (DetailVersionSelector.kt): an explicit Version pick,
    /// else Auto inside the current edition (the Edition pick, else the last-played edition, else the
    /// preferred cut by name whose Auto file compares best). History picks only the edition, except a later part of an item in
    /// progress. Plain Auto applies <see cref="DisplayVersionMatch.Current"/> (Bale's display
    /// resolution matching) inside the edition.
    /// </summary>
    internal static FileVersion? SelectDisplayVersion(ItemDetail detail, PlaybackSelection selection, string? preferredQuality = null) =>
        SelectDisplayVersion(detail, selection.FileId, selection.EditionId, preferredQuality);

    internal static FileVersion? SelectDisplayVersion(ItemDetail detail, string? selectedFileId, string? editionId,
        string? preferredQuality = null) =>
        SelectVersion(detail.Versions, DisplayVersionMatch.Current, selectedFileId, detail.LastFileId, preferredQuality,
            detail.PlaybackVariants, editionId, detail.LastEditionKey, detail.PlaybackPositionSeconds > 0);

    /// <summary>Versions without a detail: editions come from the files' edition keys alone.</summary>
    internal static FileVersion? SelectDisplayVersion(IReadOnlyList<FileVersion> versions,
        string? selectedFileId = null, string? lastFileId = null, string? preferredQuality = null) =>
        SelectVersion(versions, DisplayVersionMatch.Current, selectedFileId, lastFileId, preferredQuality);

    // Version choice was already Rust before slice 26 (slice 6); both sides share it.
    internal static FileVersion? SelectVersion(IReadOnlyList<FileVersion> versions, DisplayVersionMatch? match,
        string? selectedFileId = null, string? lastFileId = null, string? preferredQuality = null,
        IReadOnlyList<PlaybackVariant>? variants = null, string? editionId = null, string? lastEditionKey = null,
        bool inProgress = false) =>
        Current.SelectVersion(versions, match, selectedFileId, lastFileId, preferredQuality, variants, editionId, lastEditionKey, inProgress);

    /// <summary>Only resolution and dynamic range appear in the quiet readout, never codecs.</summary>
    internal static string VersionCompactLabel(FileVersion? version)
    {
        if (version is null)
        {
            return "Auto";
        }

        var resolution = NonEmpty(version.Resolution);
        // The pinned API has dimensions instead of VideoTrack.resolution (TvPlaybackFormatting.kt).
        resolution ??= version.VideoTracks?.FirstOrDefault(track => track.Height is > 0) is { Height: { } height }
            ? height.ToString(CultureInfo.InvariantCulture) + "p" : null;
        var tokens = new[]
        {
            DisplayResolution(resolution),
            IsDolbyVision(version) ? "DV" : IsHdr(version) ? "HDR" : null,
        }.OfType<string>();
        var label = string.Join(" · ", tokens);
        return label.Length == 0 ? "Auto" : label;
    }

    /// <summary>
    /// A Dolby Vision codec (dvhe/dvh1/dva1/dvav) or any track with DV metadata, a DV profile or a
    /// DV range. Implemented in Rust (native/bale-core/src/formatting.rs).
    /// </summary>
    internal static bool IsDolbyVision(FileVersion version) =>
        Reference.PlaybackFormatting.IsDolbyVision(version);

    private static bool IsHdr(FileVersion version) =>
        version.Hdr == true || (version.VideoTracks ?? []).Any(track =>
            track.Hdr10Plus == true || IsHdrRange(track.VideoRangeType) || IsHdrRange(track.VideoRange));

    // The pinned VideoTrack has video_range[_type], not Android's hdr / hdr_format fields.
    private static bool IsHdrRange(string? value) => NonEmpty(value)?.ToLowerInvariant() is { } range
        && (range.Contains("hdr") || range.Contains("hlg") || HdrFormatIndicatesDolbyVision(range));

    private static bool HdrFormatIndicatesDolbyVision(string? value)
    {
        var lowered = value?.Trim().ToLowerInvariant();
        return lowered is not null && (lowered.Contains("dolby") || lowered.Contains("dovi")
            || Regex.Split(lowered, "[^a-z0-9]+", RegexOptions.CultureInvariant).Contains("dv"));
    }

    /// <summary>
    /// A version label's height: the first 3–4 digit number (optionally p/i), else named tiers (8K,
    /// 4K/UHD, QHD, FHD, HD, SD), else 0. Implemented in Rust (native/bale-core/src/formatting.rs).
    /// </summary>
    internal static int ResolutionRank(string? value) =>
        Reference.PlaybackFormatting.ResolutionRank(value);

    private static string? DisplayResolution(string? value)
    {
        var token = NonEmpty(value);
        var lowered = token?.ToLowerInvariant();
        return lowered switch
        {
            null => null,
            var label when label.Contains("4320") || label.Contains("8k") => "8K",
            var label when label.Contains("2160") || label == "4k" || label.Contains("uhd") => "4K",
            var label when label.Contains("1080") => "1080P",
            var label when label.Contains("720") => "720P",
            _ => token!.ToUpperInvariant(),
        };
    }

    private static string? NonEmpty(string? value) => value?.Trim() is { Length: > 0 } trimmed ? trimmed : null;

}
