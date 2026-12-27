using Bale.Core.Settings;
using Bale.Core.Settings.HomeSections;

namespace Bale.Core.Native;

/// <summary>One version of the settings Rust remembers, as the two feeds hand it out.</summary>
/// <param name="Viewer">Whose settings these are: another number after every change of account or profile.</param>
internal sealed record KnownSettings(ulong Viewer, KnownPlaybackSettings Playback, KnownSubtitleSettings Subtitles)
{
    public static KnownSettings From(KnownSettingsAnswer answer) =>
        new(answer.Viewer, KnownPlaybackSettings.From(answer.Playback), KnownSubtitleSettings.From(answer.Subtitles));
}

/// <param name="WasRead">The server has said which settings it knows.</param>
internal sealed record KnownPlaybackSettings(BooleanSetting AutoPlayNext, BooleanSetting NextUpEnabled, IntegerSetting NextUpPromptSeconds,
    IntroSkipSetting IntroSkip, BooleanSetting AutoSkipCredits, AudioLanguageSetting AudioLanguage, IReadOnlyList<string> AudioLanguageSuggestions,
    BufferingQualitySetting BufferingQuality, bool WasRead)
{
    public static KnownPlaybackSettings From(PlaybackSettingsAnswer answer)
    {
        var (intro, language, buffering) = (answer.IntroSkipMode, answer.AudioLanguage, answer.BufferingQualityMode);
        return new(Boolean(answer.AutoPlayNext), Boolean(answer.NextUpEnabled),
            new(answer.NextUpPromptSeconds.Value, answer.NextUpPromptSeconds.DeviceOverride, answer.NextUpPromptSeconds.Known),
            new(IntroSkipModes.FromWire(intro.Value) ?? IntroSkipModes.Default, intro.DeviceOverride, intro.Known),
            Boolean(answer.AutoSkipCredits),
            new(language.Value, language.DeviceOverride, answer.OffersOriginalLanguage, language.Known),
            answer.AudioLanguageSuggestions,
            new(BufferingQualityModes.FromWire(buffering.Value) ?? BufferingQualityModes.Default, buffering.DeviceOverride, buffering.Known),
            answer.WasRead);
    }

    private static BooleanSetting Boolean(SettingAnswer<bool> setting) => new(setting.Value, setting.DeviceOverride, setting.Known);
}

internal sealed record KnownSubtitleSettings(SubtitlePreferences Preferences, IReadOnlyList<string> LanguageSuggestions, SubtitleAppearanceSetting Appearance)
{
    public static KnownSubtitleSettings From(SubtitleSettingsAnswer answer) => new(
        new(answer.Language.Value, SubtitleModes.FromWire(answer.Mode.Value) ?? SubtitleModes.Default, answer.ShowForced.Value,
            answer.Language.Known || answer.Mode.Known || answer.ShowForced.Known),
        answer.Suggestions,
        new(BaleCoreSubtitleAppearance.FromAnswer(answer.Appearance.Value), answer.Appearance.DeviceOverride, answer.Appearance.Known,
            answer.TextOpacitySupported));
}

/// <summary>What <c>bale_core_settings_known</c> answers.</summary>
internal sealed record KnownSettingsAnswer(ulong Viewer, PlaybackSettingsAnswer Playback, SubtitleSettingsAnswer Subtitles);

/// <summary>A setting as the server resolves it for the profile on this device.</summary>
/// <param name="DeviceOverride">This device has a value of its own.</param>
/// <param name="Known">False while <paramref name="Value"/> is only the default.</param>
internal sealed record SettingAnswer<T>(T Value, bool DeviceOverride, bool Known);

/// <summary>settings_calls/playback.rs.</summary>
/// <param name="AudioLanguage">Empty for the title's original language.</param>
/// <param name="BufferingQualityMode">Never known on a server without the setting, like <paramref name="NextUpEnabled"/>.</param>
/// <param name="WasRead">The server has said which settings it knows.</param>
internal sealed record PlaybackSettingsAnswer(SettingAnswer<bool> AutoPlayNext, SettingAnswer<int> NextUpPromptSeconds,
    SettingAnswer<string> IntroSkipMode, SettingAnswer<bool> AutoSkipCredits, SettingAnswer<string> AudioLanguage,
    string[] AudioLanguageSuggestions, bool OffersOriginalLanguage, SettingAnswer<string> BufferingQualityMode, SettingAnswer<bool> NextUpEnabled,
    bool WasRead);

/// <summary>settings_calls/subtitles.rs.</summary>
/// <param name="Language">Empty for no preference.</param>
/// <param name="Suggestions">The languages seen in the library.</param>
internal sealed record SubtitleSettingsAnswer(SettingAnswer<string> Language, string[] Suggestions, SettingAnswer<string> Mode,
    SettingAnswer<bool> ShowForced, SettingAnswer<SubtitleAppearanceAnswer> Appearance, bool TextOpacitySupported);

/// <summary>A complete appearance in the server's words (subtitle_appearance.rs).</summary>
internal sealed record SubtitleAppearanceAnswer(string FontSize, string FontFamily, string FontColor, int TextOpacity, string BackgroundColor,
    string BackgroundStyle, int BackgroundOpacity, bool TextOutline, string TextOutlineColor, string Position);

/// <summary>The call <c>home_rows.choices</c> (settings_calls/row_choices.rs): what doesn't depend on the viewer's language.</summary>
/// <param name="Recipes">Under the official headings, in their order.</param>
/// <param name="OtherRecipes">Under headings of the server's own, still to be sorted by them.</param>
/// <param name="Server">Still to be sorted by title.</param>
internal sealed record RowChoicesAnswer(RecipeChoice[] Recipes, RecipeChoice[] OtherRecipes, OwnCollectionAnswer[] Own, CollectionChoice[] Server);

/// <param name="ItemCount">0 also when the server doesn't say.</param>
internal sealed record OwnCollectionAnswer(string Id, string Name, long ItemCount);
