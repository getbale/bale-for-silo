using System.Globalization;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Bale.Core.Tests.Reference;

/// <summary>The Calendar's texts as the generated Rust source has them (calendar_locale_table.rs).</summary>
internal static partial class CalendarLocaleRows
{
    /// <summary>Each language with its fields: a name with a colon, then its strings. In the order of the source.</summary>
    public static IReadOnlyList<KeyValuePair<string, string?[]>> All { get; } =
        File.ReadAllLines(Path.Combine(AppContext.BaseDirectory, "bale-core-src", "calendar_locale_table.rs"))
            .Select(line => Row().Match(line)).Where(match => match.Success)
            .Select(match => KeyValuePair.Create(match.Groups[1].Value, Strings(match.Groups[2].Value))).ToArray();

    private static readonly Dictionary<string, string> Seasons =
        All.ToDictionary(row => row.Key, row => row.Value[Array.IndexOf(row.Value, "season:") + 1]!);

    /// <summary>The culture's language, else English.</summary>
    public static string Language(CultureInfo culture)
    {
        for (var locale = culture; locale.Name.Length > 0; locale = locale.Parent)
            if (Seasons.ContainsKey(locale.Name)) return locale.Name;
        return "en";
    }

    /// <summary>What a season is called, with <c>{season}</c> for its number.</summary>
    public static string Season(CultureInfo culture) => Seasons[Language(culture)];

    private static string?[] Strings(string fields) => Token().Matches(fields).Select(token =>
        token.Groups[1].Success ? token.Groups[1].Value + ":" : token.Value == "None" ? null : JsonSerializer.Deserialize<string>(token.Value)).ToArray();

    [GeneratedRegex("""^    \("([\w-]+)", CalendarCopy \{ (.*) \}\),$""")]
    private static partial Regex Row();

    /// <summary>A field name, a missing label or a string literal (the generator writes JSON's escapes, which Rust shares).</summary>
    [GeneratedRegex("""(\w+): |"(?:\\.|[^"\\])*"|None""")]
    private static partial Regex Token();
}
