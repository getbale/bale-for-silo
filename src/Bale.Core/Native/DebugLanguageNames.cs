#if DEBUG_SERVER
using System.Globalization;
using System.Text;

namespace Bale.Core.Native;

/// <summary>
/// Debug only (<c>bale-debug.sh language-names</c>): the languages, scripts and regions that .NET names otherwise on this
/// device than native/bale-core/src/language_names_table.rs, which the labels and badges take their names from. .NET keeps
/// every culture it was asked for until the app closes.
/// </summary>
public static class DebugLanguageNames
{
    public const string Usage = "usage: GET /language-names\n";

    /// <summary>One line per name that differs, then how many do.</summary>
    public static string Differences() => Differences(Tags());

    internal static string Differences(string[] tags)
    {
        var text = new StringBuilder();
        var count = 0;
        foreach (var (tag, _, badge) in Names(tags))
        {
            var table = badge ?? tag;
            var (english, display) = Here(tag);
            if (table == english && table == display) continue;
            count++;
            text.Append(tag).Append(": \"").Append(table).Append("\", here \"").Append(english).Append('"');
            if (display != english) text.Append(", in its own language \"").Append(display).Append('"');
            text.Append('\n');
        }
        return text.Append(CultureInfo.InvariantCulture, $"{count} of {tags.Length} names differ\n").ToString();
    }

    /// <summary>What a track's label and a title's original-language badge say for each tag; null where a badge shows the tag itself.</summary>
    internal static IEnumerable<(string Tag, string? Label, string? Badge)> Names(string[] tags)
    {
        var names = BaleCoreNative.Call("language.names", tags, BaleCoreJson.Default.StringArray, BaleCoreJson.Default.StringArrayArray);
        return tags.Zip(names, (tag, pair) => (tag, (string?)pair[0], (string?)pair[1]));
    }

    /// <summary>Every code of two or three letters, every region, and the tags .NET has cultures for.</summary>
    private static string[] Tags()
    {
        var letters = Enumerable.Range('a', 26).Select(letter => ((char)letter).ToString()).ToArray();
        var pairs = letters.SelectMany(first => letters, (first, second) => first + second).ToArray();
        return pairs.Concat(pairs.SelectMany(pair => letters, (pair, third) => pair + third))
            .Concat(pairs.Select(pair => "en-" + pair.ToUpperInvariant()))
            .Concat(CultureInfo.GetCultures(CultureTypes.AllCultures).Select(culture => culture.Name).Where(name => name.Contains('-')))
            .Distinct().ToArray();
    }

    private static (string English, string Display) Here(string tag)
    {
        try
        {
            var culture = CultureInfo.GetCultureInfo(tag);
            return (culture.EnglishName, culture.DisplayName);
        }
        catch (CultureNotFoundException)
        {
            return (tag, tag);
        }
    }
}
#endif
