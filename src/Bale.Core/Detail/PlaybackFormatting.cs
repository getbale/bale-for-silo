using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>The detail hero's read-only playback labels (TvPlaybackFormatting.kt).</summary>
public static partial class PlaybackFormatting
{
    /// <summary>
    /// The file a detail page shows and Play starts (DetailVersionSelector.kt): an explicit Version pick,
    /// else Auto inside the current edition (the Edition pick, else the last-played edition, else the
    /// first edition in server order). History picks only the edition, except a later part of an item in
    /// progress. Plain Auto applies <see cref="DisplayVersionMatch.Current"/> (Bale's display
    /// resolution matching) inside the edition, keeping server order among eligible files.
    /// </summary>
    public static FileVersion? SelectDisplayVersion(ItemDetail detail, PlaybackSelection selection, string? preferredQuality = null) =>
        SelectDisplayVersion(detail, selection.FileId, selection.EditionId, preferredQuality);

    public static FileVersion? SelectDisplayVersion(ItemDetail detail, string? selectedFileId, string? editionId,
        string? preferredQuality = null) =>
        SelectVersion(detail.Versions, DisplayVersionMatch.Current, selectedFileId, detail.LastFileId, preferredQuality,
            detail.PlaybackVariants, editionId, detail.LastEditionKey, detail.PlaybackPositionSeconds > 0);

    /// <summary>Versions without a detail: editions come from the files' edition keys alone.</summary>
    public static FileVersion? SelectDisplayVersion(IReadOnlyList<FileVersion> versions,
        string? selectedFileId = null, string? lastFileId = null, string? preferredQuality = null) =>
        SelectVersion(versions, DisplayVersionMatch.Current, selectedFileId, lastFileId, preferredQuality);

    /// <summary>
    /// <see cref="SelectDisplayVersion(ItemDetail, PlaybackSelection, string?)"/> with an explicit match;
    /// null is the official Auto. Implemented in Rust (native/bale-core/src/formatting.rs).
    /// </summary>
    public static FileVersion? SelectVersion(IReadOnlyList<FileVersion> versions, DisplayVersionMatch? match,
        string? selectedFileId = null, string? lastFileId = null, string? preferredQuality = null,
        IReadOnlyList<PlaybackVariant>? variants = null, string? editionId = null, string? lastEditionKey = null,
        bool inProgress = false)
    {
        if (versions.Count == 0) return null;
        var index = BaleCoreNative.Call("formatting.select_version", writer => BaleCoreDetailLabels.WriteVersionChoice(writer,
            versions, match, selectedFileId, lastFileId, preferredQuality, variants, editionId, lastEditionKey, inProgress),
            BaleCoreJson.Default.NullableInt32);
        return index is { } chosen ? versions[chosen] : null;
    }

    /// <summary>
    /// Only resolution and dynamic range appear in the quiet readout, never codecs. Implemented in Rust
    /// (native/bale-core/src/formatting/version_labels.rs), like the menu's two labels below.
    /// </summary>
    public static string VersionCompactLabel(FileVersion? version) =>
        version is null ? "Auto" : BaleCoreDetailLabels.Version(version).Compact;

    /// <summary>A Version row's title.</summary>
    public static string VersionShortLabel(FileVersion version) => BaleCoreDetailLabels.Version(version).Short;

    /// <summary>A Version row's second line.</summary>
    public static string VersionDetailLabel(FileVersion version) => BaleCoreDetailLabels.Version(version).Detail;

    /// <summary>
    /// A Dolby Vision codec (dvhe/dvh1/dva1/dvav) or any track with DV metadata, a DV profile or a
    /// DV range. Implemented in Rust (native/bale-core/src/formatting.rs).
    /// </summary>
    public static bool IsDolbyVision(FileVersion version) =>
        BaleCoreNative.Call("formatting.is_dolby_vision", writer => writer.Server("version", version), BaleCoreJson.Default.Boolean);

    /// <summary>
    /// A version label's height: the first 3–4 digit number (optionally p/i), else named tiers (8K,
    /// 4K/UHD, QHD, FHD, HD, SD), else 0. Implemented in Rust (native/bale-core/src/formatting.rs).
    /// </summary>
    internal static int ResolutionRank(string? value) =>
        BaleCoreNative.Call("formatting.resolution_rank", value, BaleCoreJson.Default.String, BaleCoreJson.Default.Int32);
}
