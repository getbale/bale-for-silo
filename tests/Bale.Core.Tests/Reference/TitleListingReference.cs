// What `bale-cli detail` printed of a title's files until Rust wrote these lines (docs/rust-port.md, step 4c). For differential
// tests only.
using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference.DetailLabels;

internal static class TitleListingReference
{
    public static IEnumerable<string> Lines(ItemDetail detail)
    {
        foreach (var version in detail.Versions)
        {
            yield return File(version);
            foreach (var track in version.VideoTracks ?? [])
            {
                yield return $"    video codec={track.Codec} {track.Width}x{track.Height} bits={track.BitDepth} transfer={track.ColorTransfer} fps={track.FrameRate}";
            }

            // Silo's alternate-version fallback only moves between files with matching keys.
            if (!string.IsNullOrEmpty(version.EditionKey) || !string.IsNullOrEmpty(version.PresentationGroupKey) || !string.IsNullOrEmpty(version.PresentationKind))
                yield return $"    edition={version.EditionKey} group={version.PresentationGroupKey} kind={version.PresentationKind} part={version.PresentationPartIndex}";
            var audio = version.AudioTracks ?? [];
            foreach (var row in PlaybackFormatting.SelectorOptions(PlaybackSelectorKind.Audio, detail, new(version.FileId)))
            {
                // The original failed on the second of two files of one id when the first, whose rows these are, has more tracks.
                if (row.TrackIndex is not { } i || i >= audio.Count) continue;
                var track = audio[i];
                yield return $"    audio #{i} codec={track.Codec} lang={track.Language} layout={track.Layout} title=\"{track.Title}\": {row.Title}, {row.Detail}";
            }
            var subtitles = version.SubtitleTracks ?? [];
            for (var i = 0; i < subtitles.Count; i++)
            {
                var track = subtitles[i];
                yield return $"    subtitle #{i} codec={track.Codec} lang={track.Language} external={track.External} forced={track.Forced}";
            }
        }
    }

    public static string File(FileVersion version)
    {
        var summary = string.Join(" · ", new[]
        {
            PlaybackFormatting.VersionCompactLabel(version), PlaybackFormatting.VersionDetailLabel(version),
        }.Where(label => !string.IsNullOrWhiteSpace(label)));
        return $"  version file={version.FileId} {summary}";
    }
}
