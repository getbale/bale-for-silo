using Bale.Core.Detail;

namespace Bale.Core.Playback;

/// <summary>What the player calls a title.</summary>
public static class PlaybackControlsText
{
    /// <summary>The episode's own title for an episode, the title otherwise.</summary>
    public static string Title(ItemDetail detail) =>
        detail.Type == "episode" && !string.IsNullOrWhiteSpace(detail.Subtitle) ? detail.Subtitle.Trim() : detail.Title;
}
