using System.Text.RegularExpressions;

namespace Bale.Core.Tests.Reference;

/// <summary>LanguageOptions.isPreservableTag, as the C# settings feeds read a stored language with it.</summary>
internal static partial class LanguageTagReference
{
    /// <summary>A language tag, not "Off", "Default" or "und".</summary>
    public static bool IsPreservable(string? value) =>
        !string.IsNullOrWhiteSpace(value)
        && !value.Equals("Off", StringComparison.OrdinalIgnoreCase)
        && !value.Equals("Default", StringComparison.OrdinalIgnoreCase)
        && LanguageTag().IsMatch(value)
        && SubtitleLanguage.Key(value) is not null;

    [GeneratedRegex("^[a-zA-Z]{2,3}([-_][a-zA-Z0-9]{1,8})*$")]
    private static partial Regex LanguageTag();
}
