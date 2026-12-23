using Bale.Core.Native;

namespace Bale.Core.Playback;

public sealed partial class PlaybackClient
{
    /// <summary>
    /// The playing file's effective markers (<c>GET /api/v2/markers/files/{file_id}</c>, getFileMarkers): every occurrence
    /// from <c>marker_segments</c>. The catalog detail Bale starts from carries only the first occurrence of each kind, and
    /// the server fills on-demand online markers only for a read that names the file, as the TV apps' watch read does
    /// (TvPlayerViewModel.kt reconcileMarkers; silo-server playback_lazy_markers.go, watch_state_service.go).
    /// </summary>
    public async Task<MarkerTimeline> FileMarkersAsync(string fileId, CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(fileId);
        var scope = _captureScope();
        // Their page holds the timeline as Rust made it of the answer (playback_calls/markers.rs).
        var (_, page) = await _native.CallForPageAsync("playback.markers", BaleCoreApiJson.Default.JsonElement, cancellationToken,
            arguments => arguments.WriteString("file", fileId), scope.Request).ConfigureAwait(false);
        using (page)
        {
            scope.Request.CheckCurrent();
            return page is null ? throw new InvalidDataException("The server returned no markers.")
                : new MarkerTimeline(BaleCoreSkipMarkers.bale_core_page_markers(page));
        }
    }
}
