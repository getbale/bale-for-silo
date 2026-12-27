using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// The player's answer to "which episode should the series page land on" (tvOS SeriesPlaybackReturn, Android
/// e727c9af5), handed across the Up Next player replacements to the title's page underneath. One-shot: the page takes it on
/// return, and leaves one of another series aside; a later page finds nothing. UI thread.
/// </summary>
internal static class SeriesReturn
{
    private static SeriesPlaybackReturn? _pending;

    public static void Record(SeriesPlaybackReturn? value) => _pending = value;

    public static SeriesPlaybackReturn? Take()
    {
        var pending = _pending;
        _pending = null;
        return pending;
    }
}
