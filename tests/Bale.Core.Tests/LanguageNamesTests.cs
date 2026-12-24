using Bale.Core.Native;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// native/bale-core/src/language.rs names languages from a table of its own: what the labels and badges said when they asked
/// .NET. The names here are the same in every ICU of the last years; bale-debug.sh language-names compares them all.
/// </summary>
public class LanguageNamesTests
{
    private static readonly string[] Codes =
    [
        "ar", "bg", "bn", "ca", "cs", "da", "de", "el", "en", "es", "et", "eu", "fa", "fi", "fil", "fr", "ga", "gl", "he", "hi", "hr", "hu",
        "hy", "id", "is", "it", "ja", "ka", "kk", "km", "kn", "ko", "la", "lt", "lv", "mk", "ml", "mn", "mr", "ms", "ne", "nl", "nn", "no",
        "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "sw", "ta", "te", "th", "tl", "tr", "uk", "ur", "uz", "vi", "zh", "zu", "yue",
        "eng", "fre", "fra", "ger", "deu", "spa", "por", "jpn", "kor", "chi", "zho", "rus", "ita", "nld", "dut", "swe", "nor", "dan", "fin",
        "cze", "ces", "gre", "ell", "heb", "tur", "hun", "tha", "vie", "ukr", "rum", "ron", "slo", "slk", "ice", "isl", "per", "fas", "ewe",
        "und", "iv", "mul", "mis", "zxx", "qaa", "xx", "zz", "xyz",
    ];

    private static readonly string[] Tags =
    [
        "en-US", "en-GB", "en_US", "EN-us", "pt-BR", "pt-PT", "es-ES", "es-MX", "es-419", "fr-CA", "de-AT", "zh-CN", "zh-TW", "zh-Hans",
        "zh-Hant", "zh-Hans-CN", "zh-Hant-HK", "zh_Hant_TW", "sr-Latn", "sr-Cyrl", "sr-Latn-RS", "nb-NO", "und-US", "en-001",
        "zz-invalid-code", "en-", "-en", "e", "1", "??", "English", "Brazilian Portuguese", "english", "commentary", "", " ", " en ",
    ];

    [Fact]
    public void LabelsAndBadgesSayWhatTheySaidWithDotNetsNames()
    {
        foreach (var (tag, label, badge) in DebugLanguageNames.Names([.. Codes, .. Tags]))
        {
            Assert.Equal((tag, Reference.DetailLabels.PlaybackFormatting.LanguageDisplayName(tag)), (tag, label));
            // A blank one has no badge at all, which card_overlay.rs sees to.
            if (!string.IsNullOrWhiteSpace(tag)) Assert.Equal((tag, CardOverlayValuesReference.LanguageName(tag)), (tag, badge ?? tag));
        }
    }

    [Fact]
    public void TheDebugCommandListsTheNamesThatDiffer()
    {
        Assert.Equal("0 of 3 names differ\n", DebugLanguageNames.Differences(["en", "pt-BR", "not a tag"]));
        // The table has no names for varieties of a language.
        var lines = DebugLanguageNames.Differences(["en", "ca-ES-valencia"]).Split('\n');
        Assert.Equal("ca-ES-valencia: \"Catalan (Spain, VALENCIA)\", here \"Catalan (Spain, Valencian)\"", lines[0]);
        Assert.Equal("1 of 2 names differ", lines[1]);
    }
}
