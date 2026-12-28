using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// What a film needs of the menus' memory before it opens. Rust draws the menus, and a page that nobody sees has given its pictures
/// back already; what is left is .NET's own.
/// </summary>
internal static class UiResidency
{
    private static bool _isPlayback;

    /// <summary>A film starts. The memory that the menus left is freed once: a pause, a retry or a new plan needs none.</summary>
    internal static void EnterPlayback()
    {
        if (_isPlayback) return;
        _isPlayback = true;
        _ = PlaybackMemoryRelease.Shared.Schedule();
    }

    /// <summary>The player was left, and no other took its place.</summary>
    internal static void PlayerLeft() => _isPlayback = false;
}
