using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Native;

namespace Bale.Core.Settings;

/// <summary>
/// The language pickers' choices and labels (silo-android shared LanguageOptions.kt): the manifest's suggested language
/// floor, then the server's suggested values, then the current value, each language once; "no preference" leads with
/// the setting's own unset label. Labels are the languages' English names, as Bale's track labels are.
/// </summary>
public static partial class SettingsLanguages
{
    public const string SubtitleLanguageKey = "playback.subtitle_language";

    /// <summary>The picker id and stored spelling of "no preference" (the server stores it as no row; LanguageOptions.UNSET).</summary>
    public const string Unset = "";

    /// <summary>The manifest's unset_label for <c>playback.subtitle_language</c>.</summary>
    public const string SubtitleUnsetLabel = "None";

    /// <summary>The manifest's unset_label for <c>playback.audio_language</c> since revision 35.</summary>
    public const string AudioUnsetLabel = "Original language";

    /// <summary>The stored spelling of a title's original language, chosen over the profile's own language.</summary>
    public const string AudioOriginal = "x-silo-original";

    /// <summary>Settings › Subtitles › Profile: the row and the picker title (settings_control_language).</summary>
    public const string SubtitleTitle = "Language";

    /// <summary>
    /// The manifest's <c>playback_subtitle_languages</c>, with the regional and script variants of revision 8 (Android
    /// 2d86ddd4d): whoever wants Brazilian Portuguese or Traditional Chinese gets it before the other variant.
    /// </summary>
    public static IReadOnlyList<string> SubtitleFloor { get; } =
    [
        "ar", "bn", "bg", "zh", "zh-Hans", "zh-Hant", "hr", "cs", "da", "nl", "en", "en-US", "en-GB", "fi", "fr", "fr-CA",
        "de", "el", "he", "hi", "hu", "id", "it", "ja", "ko", "ms", "no", "fa", "pl", "pt", "pt-BR", "pt-PT", "ro", "ru",
        "sk", "sl", "es", "es-419", "es-ES", "sv", "ta", "te", "th", "tr", "uk", "vi",
    ];

    /// <summary>LanguageOptions.options for the subtitle language: None, the floor, suggestions, then the current value.</summary>
    public static IReadOnlyList<SettingsChoice> SubtitleOptions(string? current, IEnumerable<string>? suggested) =>
        [new(Unset, SubtitleUnsetLabel), .. Named(SubtitleFloor, current, suggested)];

    /// <summary>LanguageOptions.label: the unset label for no preference or a value that is not a language tag.</summary>
    public static string SubtitleLabel(string? tag) =>
        string.IsNullOrWhiteSpace(tag) || !IsPreservable(tag) ? SubtitleUnsetLabel : Name(tag.Trim());

    /// <summary>
    /// The spoken languages to choose from: the manifest's <c>playback_audio_languages</c> are the subtitles' ones. The
    /// original language leads on a server that knows it.
    /// </summary>
    public static IReadOnlyList<SettingsChoice> AudioOptions(string? current, IEnumerable<string>? suggested, bool offersOriginal)
    {
        var languages = Named(SubtitleFloor, current, suggested);
        return offersOriginal ? [new(AudioOriginal, AudioUnsetLabel), .. languages] : languages;
    }

    /// <summary>The choice that stands for this device's own audio language ("" is the original one).</summary>
    public static string AudioId(string language) => language.Length == 0 ? AudioOriginal : language;

    /// <summary>This device's own audio language; none is the title's original language (the manifest's unset_label).</summary>
    public static string AudioLabel(string tag) => tag.Length == 0 ? AudioUnsetLabel : Name(tag);

    /// <summary>
    /// LanguageOptions.namedOptions: each language once by its alias-aware identity. A suggestion never replaces a floor
    /// entry; the current value does, so an exact stored spelling (pt-BR, eng) stays the one that is checked.
    /// </summary>
    internal static IReadOnlyList<SettingsChoice> Named(IEnumerable<string> floor, string? current, IEnumerable<string>? suggested)
    {
        var values = new List<string>();
        var indexByLanguage = new Dictionary<string, int>(StringComparer.Ordinal);
        foreach (var value in floor) Add(value, replaceAlias: false);
        foreach (var value in suggested ?? []) Add(value, replaceAlias: false);
        if (current is not null) Add(current, replaceAlias: true);
        return values.Select(value => new SettingsChoice(value, Name(value))).ToList();

        void Add(string raw, bool replaceAlias)
        {
            var value = raw.Trim();
            if (!IsPreservable(value)) return;
            var identity = Identity(value);
            if (indexByLanguage.TryGetValue(identity, out var existing))
            {
                if (replaceAlias) values[existing] = value;
                return;
            }
            indexByLanguage[identity] = values.Count;
            values.Add(value);
        }
    }

    /// <summary>LanguageOptions.isPreservableTag: a language tag, not "Off", "Default" or "und".</summary>
    public static bool IsPreservable(string? value) =>
        !string.IsNullOrWhiteSpace(value)
        && !value.Equals("Off", StringComparison.OrdinalIgnoreCase)
        && !value.Equals("Default", StringComparison.OrdinalIgnoreCase)
        && LanguageTag().IsMatch(value)
        && Primary(value) is not null;

    /// <summary>
    /// LanguagePresentation.android.kt canonicalLanguageIdentity: lower case, '_' as '-', an ISO 639-2 primary folded to
    /// 639-1, and the script and region subtags kept, so "eng" and "en" are one language and "pt" and "pt-BR" two.
    /// </summary>
    internal static string Identity(string tag)
    {
        var parts = tag.Trim().ToLowerInvariant().Replace('_', '-').Split('-');
        parts[0] = Primary(parts[0]) ?? parts[0];
        return string.Join("-", parts);
    }

    /// <summary>
    /// The comparable primary language: lower-cased, region dropped, ISO 639-2 folded to 639-1; null for missing, blank or
    /// "und". Rust's (native/bale-core/src/language.rs, with the SubtitleLanguage.kt alias table), as its track menus use it.
    /// </summary>
    internal static string? Primary(string? value) =>
        BaleCoreNative.Call("language.subtitle_language_key", value, BaleCoreJson.Default.String, BaleCoreJson.Default.String);

    /// <summary>The tag's English name ("Portuguese (Brazil)" for pt-BR); the upper-cased tag when it has none.</summary>
    internal static string Name(string tag)
    {
        var normalized = tag.Replace('_', '-');
        foreach (var candidate in new[] { normalized, Identity(normalized) })
        {
            try
            {
                var name = CultureInfo.GetCultureInfo(candidate).EnglishName;
                if (name.Length > 0 && !name.Equals(candidate, StringComparison.OrdinalIgnoreCase)
                    && !name.StartsWith("Unknown", StringComparison.OrdinalIgnoreCase)) return name;
            }
            catch (CultureNotFoundException) { }
        }
        return normalized.ToUpperInvariant();
    }

    [GeneratedRegex("^[a-zA-Z]{2,3}([-_][a-zA-Z0-9]{1,8})*$")]
    private static partial Regex LanguageTag();
}
