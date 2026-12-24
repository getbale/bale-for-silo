using System.Text.Json;
using Bale.Core.Settings.HomeSections;

namespace Bale.Core.Native;

/// <summary>The writes of settings_calls.rs that both settings feeds use.</summary>
internal static class BaleCoreSettings
{
    /// <summary>Stores a value of the profile, or one that counts on this device only (<c>profile_device</c>).</summary>
    /// <param name="value">Writes the value.</param>
    public static Task WriteSettingAsync(this BaleCoreApi native, string key, string scope, Action<Utf8JsonWriter> value,
        CancellationToken cancellationToken) =>
        native.RunAsync("settings.write", cancellationToken, json =>
        {
            json.WriteString("key", key);
            json.WriteString("scope", scope);
            json.WritePropertyName("value");
            value(json);
        });

    /// <summary>Deletes the value of this scope: what the setting falls back to applies again.</summary>
    public static Task ClearSettingAsync(this BaleCoreApi native, string key, string scope, CancellationToken cancellationToken) =>
        native.RunAsync("settings.clear", cancellationToken, json =>
        {
            json.WriteString("key", key);
            json.WriteString("scope", scope);
        });
}

/// <summary>A setting as the server resolves it for the profile on this device.</summary>
/// <param name="DeviceOverride">This device has a value of its own.</param>
internal sealed record SettingAnswer<T>(T Value, bool DeviceOverride);

/// <summary>The call <c>settings.playback</c> (settings_calls/playback.rs).</summary>
/// <param name="AudioLanguage">Empty for the title's original language.</param>
/// <param name="BufferingQualityMode">Null on a server without the setting.</param>
/// <param name="NextUpEnabled">Null on a server without the setting.</param>
internal sealed record PlaybackSettingsAnswer(SettingAnswer<bool> AutoPlayNext, SettingAnswer<int> NextUpPromptSeconds,
    SettingAnswer<string> IntroSkipMode, SettingAnswer<bool> AutoSkipCredits, SettingAnswer<string> AudioLanguage,
    string[] AudioLanguageSuggestions, bool OffersOriginalLanguage, SettingAnswer<string>? BufferingQualityMode, SettingAnswer<bool>? NextUpEnabled);

/// <summary>The call <c>settings.subtitles</c> (settings_calls/subtitles.rs).</summary>
/// <param name="Language">Empty for no preference.</param>
/// <param name="Suggestions">The languages seen in the library.</param>
internal sealed record SubtitleSettingsAnswer(string Language, string[] Suggestions, string Mode, bool ShowForced,
    SettingAnswer<SubtitleAppearanceAnswer> Appearance, bool TextOpacitySupported);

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
