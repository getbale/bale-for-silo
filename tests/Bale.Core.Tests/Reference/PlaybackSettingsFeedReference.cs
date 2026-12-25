// The C# original of the playback settings' calls, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: PlaybackSettingsFeed without its device memory, its generations and the artwork settings. Next episode's Off
// (playback.next_up_enabled) and the audio language are newer than the port and were added here for the comparison.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Settings.Values.Item;
using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Tests.Reference;

internal sealed class PlaybackSettingsFeedReference(SiloApiClient api)
{
    private const string DeviceScope = PlaybackSettingsFeed.DeviceScope;

    private static readonly string[] BaseKeys = [PlaybackSettingsFeed.AutoPlayNextKey, PlaybackSettingsFeed.NextUpPromptSecondsKey,
        PlaybackSettingsFeed.IntroSkipModeKey, PlaybackSettingsFeed.AutoSkipCreditsKey, PlaybackSettingsFeed.AudioLanguageKey];

    public BooleanSetting AutoPlayNext { get; private set; } = new(true);
    public IntegerSetting NextUpPromptSeconds { get; private set; } = new(NextUpPrompt.DefaultSeconds);
    public IntroSkipSetting IntroSkip { get; private set; } = new();
    public BooleanSetting AutoSkipCredits { get; private set; } = new(false);
    public BufferingQualitySetting BufferingQuality { get; private set; } = new();
    public AudioLanguageSetting AudioLanguage { get; private set; } = new();
    public BooleanSetting NextUpEnabled { get; private set; } = new(true);
    public NextEpisodeSetting NextEpisode => new(!NextUpEnabled.Value ? NextEpisodeMode.Off : AutoPlayNext.Value ? NextEpisodeMode.AutoPlay : NextEpisodeMode.Ask,
        AutoPlayNext.DeviceOverride || NextUpEnabled.DeviceOverride, NextUpEnabled.Known);

    public async Task<BooleanSetting> RefreshAsync()
    {
        EffectiveSettingCollection? collection;
        bool supported = true, offersOff = true;
        try
        {
            collection = await ReadAsync([.. BaseKeys, PlaybackSettingsFeed.BufferingQualityModeKey, PlaybackSettingsFeed.NextUpEnabledKey]);
        }
        catch (Problem newest) when (newest.ResponseStatusCode is 404 or 422)
        {
            offersOff = false;
            try
            {
                collection = await ReadAsync([.. BaseKeys, PlaybackSettingsFeed.BufferingQualityModeKey]);
            }
            catch (Problem problem) when (problem.ResponseStatusCode is 404 or 422)
            {
                supported = false;
                collection = await ReadAsync(BaseKeys);
            }
        }
        var offRow = offersOff ? collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.NextUpEnabledKey) : null;
        NextUpEnabled = offersOff
            ? new BooleanSetting(SettingValueReference.Boolean(offRow?.Value) ?? true, offRow?.Scope == DeviceScope, true) : new BooleanSetting(true);
        var row = collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.AutoPlayNextKey);
        var setting = row is null ? new BooleanSetting(true, Known: true)
            : new BooleanSetting(SettingValueReference.Boolean(row.Value) ?? true, row.Scope == DeviceScope, true);
        var promptRow = collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.NextUpPromptSecondsKey);
        NextUpPromptSeconds = new IntegerSetting(
            SettingValueReference.Integer(promptRow?.Value) is { } seconds ? NextUpPrompt.Clamp(seconds) : NextUpPrompt.DefaultSeconds,
            promptRow?.Scope == DeviceScope, true);
        var introRow = collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.IntroSkipModeKey);
        IntroSkip = new IntroSkipSetting(IntroSkipModes.FromWire(SettingValueReference.Text(introRow?.Value)) ?? IntroSkipModes.Default,
            introRow?.Scope == DeviceScope, true);
        var creditsRow = collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.AutoSkipCreditsKey);
        AutoSkipCredits = new BooleanSetting(SettingValueReference.Boolean(creditsRow?.Value) ?? false, creditsRow?.Scope == DeviceScope, true);
        var languageRow = collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.AudioLanguageKey);
        var language = SettingValueReference.Text(languageRow?.Value)?.Trim();
        AudioLanguage = new AudioLanguageSetting(SettingsLanguages.IsPreservable(language) ? language! : "", languageRow?.Scope == DeviceScope,
            collection?.Revision >= 35, true);
        var modeRow = supported ? collection?.Items?.FirstOrDefault(item => item.Key == PlaybackSettingsFeed.BufferingQualityModeKey) : null;
        BufferingQuality = supported
            ? new BufferingQualitySetting(BufferingQualityModes.FromWire(SettingValueReference.Text(modeRow?.Value)) ?? BufferingQualityModes.Default,
                modeRow?.Scope == DeviceScope, true)
            : new BufferingQualitySetting();
        return AutoPlayNext = setting;
    }

    private Task<EffectiveSettingCollection?> ReadAsync(string[] keys) =>
        api.Api.V2.Settings.Values.Effective.GetAsync(c => c.QueryParameters.Keys = keys);

    public async Task<BooleanSetting> SetAutoPlayNextAsync(bool value)
    {
        await PutAsync(PlaybackSettingsFeed.AutoPlayNextKey, new UntypedBoolean(value));
        return AutoPlayNext = new BooleanSetting(value, true, true);
    }

    public async Task<NextEpisodeSetting> UseProfileNextEpisodeAsync()
    {
        if (NextUpEnabled.Known) await DeleteAsync(PlaybackSettingsFeed.NextUpEnabledKey);
        await DeleteAsync(PlaybackSettingsFeed.AutoPlayNextKey);
        await RefreshAsync();
        return NextEpisode;
    }

    public async Task<IntroSkipSetting> SetIntroSkipModeAsync(IntroSkipMode mode)
    {
        await PutAsync(PlaybackSettingsFeed.IntroSkipModeKey, new UntypedString(IntroSkipModes.Wire(mode)));
        return IntroSkip = new IntroSkipSetting(mode, true, true);
    }

    public async Task<IntroSkipSetting> UseProfileIntroSkipModeAsync()
    {
        await DeleteAsync(PlaybackSettingsFeed.IntroSkipModeKey);
        await RefreshAsync();
        return IntroSkip;
    }

    public async Task<BooleanSetting> SetAutoSkipCreditsAsync(bool value)
    {
        await PutAsync(PlaybackSettingsFeed.AutoSkipCreditsKey, new UntypedBoolean(value));
        return AutoSkipCredits = new BooleanSetting(value, true, true);
    }

    public async Task<BooleanSetting> UseProfileAutoSkipCreditsAsync()
    {
        await DeleteAsync(PlaybackSettingsFeed.AutoSkipCreditsKey);
        await RefreshAsync();
        return AutoSkipCredits;
    }

    public async Task<AudioLanguageSetting> SetAudioLanguageAsync(string language)
    {
        await PutAsync(PlaybackSettingsFeed.AudioLanguageKey, new UntypedString(language));
        return AudioLanguage = AudioLanguage with { Language = language, DeviceOverride = true, Known = true };
    }

    public async Task<AudioLanguageSetting> UseProfileAudioLanguageAsync()
    {
        await DeleteAsync(PlaybackSettingsFeed.AudioLanguageKey);
        await RefreshAsync();
        return AudioLanguage;
    }

    public async Task<IntegerSetting> SetNextUpPromptSecondsAsync(int seconds)
    {
        var value = NextUpPrompt.Clamp(seconds);
        await PutAsync(PlaybackSettingsFeed.NextUpPromptSecondsKey, new UntypedInteger(value));
        return NextUpPromptSeconds = new IntegerSetting(value, true, true);
    }

    public async Task<IntegerSetting> UseProfileNextUpPromptSecondsAsync()
    {
        await DeleteAsync(PlaybackSettingsFeed.NextUpPromptSecondsKey);
        await RefreshAsync();
        return NextUpPromptSeconds;
    }

    public async Task<BufferingQualitySetting> SetBufferingQualityModeAsync(BufferingQualityMode mode)
    {
        await PutAsync(PlaybackSettingsFeed.BufferingQualityModeKey, new UntypedString(BufferingQualityModes.Wire(mode)));
        return BufferingQuality = new BufferingQualitySetting(mode, true, true);
    }

    public async Task<BufferingQualitySetting> UseProfileBufferingQualityModeAsync()
    {
        await DeleteAsync(PlaybackSettingsFeed.BufferingQualityModeKey);
        await RefreshAsync();
        return BufferingQuality;
    }

    private Task PutAsync(string key, UntypedNode value) => api.Api.V2.Settings.Values[key].PutAsync(
        new SettingValueWrite { Value = value }, c => c.QueryParameters.Scope = PutScopeQueryParameterType.Profile_device);

    /// <summary>404: there was nothing to remove (newer than the port).</summary>
    private async Task DeleteAsync(string key)
    {
        try { await api.Api.V2.Settings.Values[key].DeleteAsync(c => c.QueryParameters.Scope = DeleteScopeQueryParameterType.Profile_device); }
        catch (Problem problem) when (problem.ResponseStatusCode == 404) { }
    }
}

/// <summary>What a setting's stored value counts as (setting_value.rs).</summary>
internal static class SettingValueReference
{
    public static bool? Boolean(UntypedNode? node) => node switch
    {
        UntypedBoolean value => value.GetValue(),
        UntypedString text when bool.TryParse(text.GetValue(), out var parsed) => parsed,
        _ => null,
    };

    public static string? Text(UntypedNode? node) => node is UntypedString text ? text.GetValue() : null;

    /// <summary>
    /// A whole number: the JSON parser types one as an integer or long, and <c>30.0</c> as a decimal. A fraction
    /// or anything else is not one.
    /// </summary>
    public static long? Integer(UntypedNode? node) => node switch
    {
        UntypedInteger value => value.GetValue(),
        UntypedLong value => value.GetValue(),
        UntypedDecimal value when decimal.Truncate(value.GetValue()) == value.GetValue() =>
            (long)Math.Clamp(value.GetValue(), long.MinValue, long.MaxValue),
        UntypedString text when long.TryParse(text.GetValue(), NumberStyles.Integer, CultureInfo.InvariantCulture, out var parsed) => parsed,
        _ => null,
    };
}
