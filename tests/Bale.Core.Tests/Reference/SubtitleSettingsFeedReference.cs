// The C# original of the subtitle settings' read, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only. What the changes of the Settings page did is in native/bale-core/tests/fixtures/viewer-settings-changes.json.
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Tests.Reference;

internal sealed class SubtitleSettingsFeedReference(SiloApiClient api)
{
    private const string LanguageKey = SubtitleSettingsFeed.LanguageKey;
    private const string ModeKey = SubtitleSettingsFeed.ModeKey;
    private const string ShowForcedKey = SubtitleSettingsFeed.ShowForcedKey;
    private const string AppearanceKey = SubtitleSettingsFeed.AppearanceKey;
    private static readonly string[] Keys = [LanguageKey, ModeKey, ShowForcedKey, AppearanceKey];

    public SubtitlePreferences Preferences { get; private set; } = new();
    public SubtitleAppearanceSetting Appearance { get; private set; } = new(SubtitleAppearance.Default);

    public async Task<SubtitlePreferences> RefreshAsync()
    {
        var collection = await api.Api.V2.Settings.Values.Effective.GetAsync(c => c.QueryParameters.Keys = Keys);
        var items = collection?.Items ?? [];
        var language = items.FirstOrDefault(item => item.Key == LanguageKey);
        var tag = SettingValueReference.Text(language?.Value)?.Trim();
        Preferences = new SubtitlePreferences(
            LanguageTagReference.IsPreservable(tag) ? tag! : string.Empty,
            SubtitleModes.FromWire(SettingValueReference.Text(items.FirstOrDefault(item => item.Key == ModeKey)?.Value)) ?? SubtitleModes.Default,
            SettingValueReference.Boolean(items.FirstOrDefault(item => item.Key == ShowForcedKey)?.Value) ?? true,
            true);
        var appearanceRow = items.FirstOrDefault(item => item.Key == AppearanceKey);
        Appearance = new SubtitleAppearanceSetting(ReferenceSubtitleAppearance.FromWire(appearanceRow?.Value),
            appearanceRow?.Scope == SubtitleSettingsFeed.DeviceScope, true);
        return Preferences;
    }
}
