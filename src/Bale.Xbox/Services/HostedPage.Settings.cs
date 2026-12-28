using System.Text.Json;
using Bale.Core;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>What Settings needs of the settings that the player reads. All else that it keeps on this Xbox is Rust's.</summary>
internal sealed partial class HostedPage
{
    private static PlayerSettings PlayerSettingsOf(SiloClient client) =>
        new(client.SubtitleSettings.MatchDevice, client.Settings.RememberedBufferingQuality);

    /// <summary>The server has the mode; a start before the next read goes by the one that is remembered.</summary>
    private void OnSettingsRequest(string? what, JsonElement request, bool isCurrent)
    {
        if (!isCurrent || _client is not { } client) return;
        if (what == "save_setting" && Text(request, "setting") == "buffering_quality_mode"
            && BufferingQualityModes.FromWire(Text(request, "value")) is { } mode)
            client.Settings.RememberBufferingQuality(mode);
    }
}
