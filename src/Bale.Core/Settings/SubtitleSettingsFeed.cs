using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Profiles;

namespace Bale.Core.Settings;

/// <summary>
/// The profile's subtitle preferences as the server resolves them for this device (ProfileSettingsController.kt
/// Snapshot): what Settings › Subtitles shows and what Detail's and Up Next's Auto subtitle start from.
/// </summary>
/// <param name="Language">A language tag; "" for no preference (the manifest's null).</param>
/// <param name="Mode">Behavior; auto when unset or unknown.</param>
/// <param name="ShowForced">Show Forced Subtitles; on by default.</param>
/// <param name="Known">False until a read succeeded.</param>
public sealed record SubtitlePreferences(string Language = "", SubtitleMode Mode = SubtitleModes.Default, bool ShowForced = true,
    bool Known = false);

/// <summary><c>playback.subtitle_appearance</c> as the server resolves it for this profile and device.</summary>
/// <param name="Value">The stored appearance merged over the contract default; the default before a read.</param>
/// <param name="DeviceOverride">This device keeps its own (scope profile_device): Only on This Device is on.</param>
/// <param name="Known">False until a read succeeded.</param>
public sealed record SubtitleAppearanceSetting(SubtitleAppearance Value, bool DeviceOverride = false, bool Known = false);

/// <summary>
/// The subtitle settings, for bale-cli and the tests: a view of what Rust remembers (viewer_settings.rs), which reads them and
/// changes them for the Settings page.
/// </summary>
public sealed class SubtitleSettingsFeed
{
    public const string LanguageKey = "playback.subtitle_language";
    public const string ModeKey = SubtitleModes.Key;
    public const string ShowForcedKey = "playback.show_forced_subtitles";
    public const string AppearanceKey = SubtitleAppearance.Key;
    public const string DeviceScope = PlaybackSettingsFeed.DeviceScope;

    private readonly BaleCoreApi _native;

    internal SubtitleSettingsFeed(BaleCoreApi native) => _native = native;

    public SubtitlePreferences Preferences => _native.Settings.Subtitles.Preferences;

    public SubtitleAppearanceSetting Appearance => _native.Settings.Subtitles.Appearance;

    /// <summary>Reads every value; a failed read throws and keeps the last known ones.</summary>
    public async Task<SubtitlePreferences> RefreshAsync(CancellationToken cancellationToken = default)
    {
        await _native.ReadSubtitleSettingsAsync(cancellationToken).ConfigureAwait(false);
        return Preferences;
    }
}
