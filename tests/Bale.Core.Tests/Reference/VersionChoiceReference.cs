// The choice of a file as native/bale-core/src/formatting.rs makes it, in C#: written from it, since the rule has had no C#
// form since it learned editions (docs/rust-port.md, step 4c). For differential tests only.
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference.DetailLabels;

/// <summary>
/// The display match of the C# rules (<see cref="DisplayVersionMatch.Current"/>), for this thread only: every test class reads
/// the app's own at the same time.
/// </summary>
internal static class ReferenceDisplay
{
    [ThreadStatic]
    private static DisplayVersionMatch? _match;

    public static DisplayVersionMatch? Match { get => _match; set => _match = value; }
}

internal sealed record PlaybackEdition(string Id, string Label, IReadOnlyList<FileVersion> Versions, IReadOnlySet<string> FileIds);

/// <summary>PlaybackEditions.kt: one edition per edition key in server order, with every presentation of it.</summary>
internal static class PlaybackEditions
{
    public static IReadOnlyList<PlaybackEdition> For(IReadOnlyList<FileVersion> versions, IReadOnlyList<PlaybackVariant>? variants = null)
    {
        if (variants is not { Count: > 0 })
        {
            return versions.GroupBy(file => Key(file.EditionKey), StringComparer.Ordinal).Select(files => new PlaybackEdition(files.Key,
                Label(files.Select(file => file.EditionRaw), files.Key), files.ToList(), Ids(files))).ToList();
        }

        // Kotlin's associateBy keeps the last catalog object for an id.
        var byId = new Dictionary<string, FileVersion>(StringComparer.Ordinal);
        foreach (var file in versions)
        {
            if (file.FileId is { } id) byId[id] = file;
        }
        var editions = new List<PlaybackEdition>();
        foreach (var cut in variants.GroupBy(variant => Key(variant.EditionKey), StringComparer.Ordinal))
        {
            var offered = cut.Select(variant => (variant.Parts ?? []).MinBy(part => part.PartIndex ?? 0)).OfType<PlaybackVariantPart>()
                .SelectMany(part => part.Versions ?? []).Select(file => file.FileId is { } id ? byId.GetValueOrDefault(id) : null).OfType<FileVersion>().ToHashSet();
            if (offered.Count == 0) continue;
            editions.Add(new PlaybackEdition(cut.Key, Label(cut.Select(variant => variant.EditionRaw), cut.Key), versions.Where(offered.Contains).ToList(),
                Ids(cut.SelectMany(variant => variant.Parts ?? []).SelectMany(part => part.Versions ?? []))));
        }
        return editions;
    }

    public static bool HasChoices(IReadOnlyList<PlaybackEdition> editions) => editions.Count > 1;

    public static PlaybackEdition? Current(IReadOnlyList<PlaybackEdition> editions, FileVersion? currentVersion) =>
        editions.FirstOrDefault(edition => currentVersion?.FileId is { } id && edition.FileIds.Contains(id)) ?? editions.FirstOrDefault();

    /// <summary>TvPlaybackSelectorRow.kt scopes Version choices to the current edition when Edition shows.</summary>
    public static IReadOnlyList<FileVersion> ScopedVersions(IReadOnlyList<FileVersion> versions,
        IReadOnlyList<PlaybackEdition> editions, FileVersion? currentVersion) =>
        HasChoices(editions) ? Current(editions, currentVersion)?.Versions ?? [] : versions;

    /// <summary>"" for the unnamed edition.</summary>
    internal static string Key(string? key) => key?.Trim() ?? "";

    private static string Label(IEnumerable<string?> raws, string key)
    {
        if (raws.FirstOrDefault(raw => !string.IsNullOrWhiteSpace(raw)) is { } raw) return raw.Trim();
        return key.Length == 0 ? "Standard" : string.Join(" ", key.Split(['_', '-'], StringSplitOptions.RemoveEmptyEntries).Select(word =>
            word.Equals("imax", StringComparison.OrdinalIgnoreCase) ? "IMAX" : word[..1].ToUpperInvariant() + word[1..]));
    }

    private static HashSet<string> Ids(IEnumerable<FileVersion> files) => files.Select(file => file.FileId).OfType<string>().ToHashSet(StringComparer.Ordinal);
}

/// <summary>DetailVersionSelector.kt with Bale's display resolution matching.</summary>
internal static class VersionChoice
{
    private static readonly string[] SequentialParts = ["multipart_movie", "split_episode"];
    private static readonly string[] SoftwareFallbacks = ["h264", "hevc", "vp9"];

    /// <summary>
    /// A picked file, else Auto inside the edition: the picked one, else the last played, else the first. History picks only the
    /// edition, but for a later part of a title in progress.
    /// </summary>
    public static FileVersion? Select(IReadOnlyList<FileVersion> versions, DisplayVersionMatch? match, string? fileId, string? lastFileId,
        string? quality, IReadOnlyList<PlaybackVariant>? variants, string? editionId, string? lastEditionKey, bool inProgress)
    {
        if (versions.Count == 0) return null;
        if (Find(fileId) is { } picked) return picked;
        var editions = PlaybackEditions.For(versions, variants);
        if (editions.Count == 0) return Auto(versions);
        var edition = Edition(editionId) ?? Edition(lastEditionKey?.Trim())
            ?? editions.FirstOrDefault(candidate => lastFileId is not null && candidate.FileIds.Contains(lastFileId)) ?? editions[0];
        if (inProgress && Find(lastFileId) is { FileId: { } id } last && edition.FileIds.Contains(id) && !ReferenceEquals(FirstPart(versions, last), last)) return last;
        return Auto(edition.Versions);

        FileVersion? Find(string? id) => id is null ? null : versions.FirstOrDefault(file => file.FileId == id);

        PlaybackEdition? Edition(string? id) => editions.FirstOrDefault(edition => edition.Id == id);

        FileVersion Auto(IReadOnlyList<FileVersion> files)
        {
            // A title of several parts starts with the first one.
            var firsts = files.Where(file => ReferenceEquals(FirstPart(versions, file), file)).ToList();
            var candidates = firsts.Count > 0 ? firsts : files;
            var known = candidates.Where(file => Reference.PlaybackFormatting.VersionHeight(file) > 0).ToList();
            if (known.Count == 0) return candidates[0];
            var wanted = string.IsNullOrWhiteSpace(quality) ? "auto" : quality.Trim().ToLowerInvariant();
            if (wanted == "auto" && match is not null) return MatchDisplay(known, match);
            var cap = wanted is "auto" or "original" or "source" or "max" ? 0 : Reference.PlaybackFormatting.ResolutionRank(wanted);
            return cap == 0 ? known[0]
                : known.FirstOrDefault(file => Reference.PlaybackFormatting.VersionHeight(file) <= cap) ?? known.OrderBy(Reference.PlaybackFormatting.VersionHeight).First();
        }
    }

    /// <summary>PlaybackParts.kt: the first part of the file's presentation, in its resolution where there is one.</summary>
    private static FileVersion FirstPart(IReadOnlyList<FileVersion> versions, FileVersion file)
    {
        if (!IsPart(file)) return file;
        var parts = versions.Where(other => IsPart(other) && other.PresentationKind == file.PresentationKind
            && other.PresentationGroupKey == file.PresentationGroupKey && other.EditionKey == file.EditionKey).ToList();
        var first = parts.Min(part => part.PresentationPartIndex);
        if (file.PresentationPartIndex == first) return file;
        var firsts = parts.Where(part => part.PresentationPartIndex == first).ToList();
        return firsts.FirstOrDefault(part => part.Resolution == file.Resolution) ?? firsts[0];

        static bool IsPart(FileVersion file) => file.PresentationPartIndex is not null && SequentialParts.Contains(file.PresentationKind);
    }

    /// <summary>
    /// The first file the display fits that the console plays well, else the first that fits, else the smallest: on the hardware
    /// decoder, in a bounded software claim, or in the hardware codecs' software fallback up to 1080p.
    /// </summary>
    private static FileVersion MatchDisplay(IReadOnlyList<FileVersion> ranked, DisplayVersionMatch match)
    {
        var hardware = match.VideoDecode.Where(claim => claim.Hardware).ToList();
        var bounded = match.VideoDecode.Where(claim => !claim.Hardware && (claim.MaxWidth ?? claim.MaxHeight) is not null
            && !SoftwareFallbacks.Contains(claim.Codec)).ToList();
        var fallback = match.VideoDecode.Where(claim => claim.Hardware || !SoftwareFallbacks.Contains(claim.Codec)
            || !(claim.MaxWidth > 1920 || claim.MaxHeight > 1080)).ToList();
        return ranked.FirstOrDefault(file => Fits(file) && IsDecodable(file)) ?? ranked.FirstOrDefault(Fits)
            ?? ranked.OrderBy(Reference.PlaybackFormatting.VersionHeight).ThenByDescending(IsDecodable).First();

        bool Fits(FileVersion file) => Reference.PlaybackFormatting.VersionHeight(file) <= match.DisplayMaxHeight;

        bool IsDecodable(FileVersion file) => HardwareTakesProfile(file) && Reference.PlaybackFormatting.Decodes(file, hardware)
            || Reference.PlaybackFormatting.Decodes(file, bounded) || FallbackAdmits(file, fallback);
    }

    /// <summary>No 4:2:2 or 4:4:4, H.264 High 10 or HEVC range extensions; an unknown profile is taken.</summary>
    private static bool HardwareTakesProfile(FileVersion file)
    {
        var track = file.VideoTracks?.FirstOrDefault();
        if (Codec(file) is not { } codec || track?.Profile?.Trim().ToLowerInvariant() is not { Length: > 0 } profile) return true;
        if (profile.Contains("4:2:2") || profile.Contains("4:4:4") || profile.Contains("rext")) return false;
        return codec switch
        {
            "h264" => !profile.Contains("high 10") && !profile.Contains("high10"),
            "hevc" => !profile.Contains("12") && !profile.Contains("range"),
            "vp9" => !profile.Contains("profile 1") && !profile.Contains("profile 3"),
            _ => true,
        };
    }

    /// <summary>A software claim of the file's own codec takes it, and it is 4:2:0 or has at most 30 frames a second.</summary>
    private static bool FallbackAdmits(FileVersion file, IReadOnlyList<VideoDecodeCapability> claims)
    {
        if (Codec(file) is not { } codec || !SoftwareFallbacks.Contains(codec)) return false;
        if (!Reference.PlaybackFormatting.Decodes(file, claims.Where(claim => !claim.Hardware && claim.Codec == codec).ToList())) return false;
        var track = file.VideoTracks?.FirstOrDefault();
        return Is420(codec, track?.Profile?.Trim().ToLowerInvariant(), track?.PixelFormat?.Trim().ToLowerInvariant())
            || Reference.PlaybackFormatting.FrameRate(track?.FrameRate) <= 30.01;
    }

    private static bool Is420(string codec, string? profile, string? pixelFormat)
    {
        if (!string.IsNullOrEmpty(pixelFormat))
            return pixelFormat.Contains("420") || new[] { "nv12", "nv21", "p010", "p016", "gray" }.Any(prefix => pixelFormat.StartsWith(prefix, StringComparison.Ordinal));
        return codec switch
        {
            "h264" => profile is "constrained baseline" or "baseline" or "main" or "extended" or "high" or "high 10" or "high 10 intra",
            "hevc" => profile is "main" or "main 10" or "main still picture",
            _ => profile is "profile 0" or "profile 2",
        };
    }

    private static string? Codec(FileVersion file) => SoftwareDecodePolicy.NormalizeCodec(
        file.VideoTracks?.FirstOrDefault()?.Codec is { } own && !string.IsNullOrWhiteSpace(own) ? own.Trim() : file.CodecVideo);
}
