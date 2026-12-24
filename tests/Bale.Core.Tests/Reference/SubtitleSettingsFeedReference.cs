// The C# original of the subtitle settings' calls, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: SubtitleSettingsFeed without its generations and Use Device Settings, which stay in C#.
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Settings.Values.Item;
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
    public IReadOnlyList<string> LanguageSuggestions { get; private set; } = [];
    public SubtitleAppearanceSetting Appearance { get; private set; } = new(SubtitleAppearance.Default);

    public async Task<SubtitlePreferences> RefreshAsync()
    {
        var collection = await api.Api.V2.Settings.Values.Effective.GetAsync(c => c.QueryParameters.Keys = Keys);
        var items = collection?.Items ?? [];
        var language = items.FirstOrDefault(item => item.Key == LanguageKey);
        var tag = SettingValueReference.Text(language?.Value)?.Trim();
        Preferences = new SubtitlePreferences(
            SettingsLanguages.IsPreservable(tag) ? tag! : string.Empty,
            SubtitleModes.FromWire(SettingValueReference.Text(items.FirstOrDefault(item => item.Key == ModeKey)?.Value)) ?? SubtitleModes.Default,
            SettingValueReference.Boolean(items.FirstOrDefault(item => item.Key == ShowForcedKey)?.Value) ?? true,
            true);
        var appearanceRow = items.FirstOrDefault(item => item.Key == AppearanceKey);
        Appearance = new SubtitleAppearanceSetting(ReferenceSubtitleAppearance.FromWire(appearanceRow?.Value),
            appearanceRow?.Scope == SubtitleSettingsFeed.DeviceScope, true, ReferenceSubtitleAppearance.SupportsTextOpacity(collection?.Revision));
        LanguageSuggestions = language?.SuggestedValues?.Where(value => !string.IsNullOrWhiteSpace(value)).ToList() ?? [];
        return Preferences;
    }

    /// <summary>404: there was nothing to remove (newer than the port).</summary>
    private async Task DeleteAsync(string key, DeleteScopeQueryParameterType scope)
    {
        try { await api.Api.V2.Settings.Values[key].DeleteAsync(c => c.QueryParameters.Scope = scope); }
        catch (Problem problem) when (problem.ResponseStatusCode == 404) { }
    }

    public async Task<SubtitlePreferences> SetLanguageAsync(string tag)
    {
        var value = tag.Trim();
        if (value.Length == 0)
            await DeleteAsync(LanguageKey, DeleteScopeQueryParameterType.Profile);
        else await PutProfileAsync(LanguageKey, new UntypedString(value));
        Preferences = Preferences with { Language = value, Known = true };
        return await ReresolveAsync();
    }

    public async Task<SubtitlePreferences> SetModeAsync(SubtitleMode mode)
    {
        await PutProfileAsync(ModeKey, new UntypedString(SubtitleModes.Wire(mode)));
        Preferences = Preferences with { Mode = mode, Known = true };
        return await ReresolveAsync();
    }

    public async Task<SubtitlePreferences> SetShowForcedAsync(bool on)
    {
        await PutProfileAsync(ShowForcedKey, new UntypedBoolean(on));
        Preferences = Preferences with { ShowForced = on, Known = true };
        return await ReresolveAsync();
    }

    public async Task<SubtitleAppearanceSetting> SetAppearanceAsync(SubtitleAppearance next)
    {
        var current = Appearance;
        var safe = next.Sanitized();
        await api.Api.V2.Settings.Values[AppearanceKey].PutAsync(
            new SettingValueWrite { Value = ReferenceSubtitleAppearance.ToWire(safe, current.TextOpacitySupported) },
            c => c.QueryParameters.Scope = current.DeviceOverride ? PutScopeQueryParameterType.Profile_device : PutScopeQueryParameterType.Profile);
        return Appearance = current with { Value = safe, Known = true };
    }

    public async Task<SubtitleAppearanceSetting> SetAppearanceOnlyOnThisDeviceAsync(bool on)
    {
        var current = Appearance;
        if (on)
        {
            await api.Api.V2.Settings.Values[AppearanceKey].PutAsync(
                new SettingValueWrite { Value = ReferenceSubtitleAppearance.ToWire(current.Value, current.TextOpacitySupported) },
                c => c.QueryParameters.Scope = PutScopeQueryParameterType.Profile_device);
            return Appearance = current with { DeviceOverride = true, Known = true };
        }
        await DeleteAsync(AppearanceKey, DeleteScopeQueryParameterType.Profile_device);
        Appearance = current with { DeviceOverride = false };
        await ReresolveAsync();
        return Appearance;
    }

    private Task PutProfileAsync(string key, UntypedNode value) => api.Api.V2.Settings.Values[key].PutAsync(
        new SettingValueWrite { Value = value }, c => c.QueryParameters.Scope = PutScopeQueryParameterType.Profile);

    private async Task<SubtitlePreferences> ReresolveAsync()
    {
        try { await RefreshAsync(); }
        catch (Exception) { }
        return Preferences;
    }
}
