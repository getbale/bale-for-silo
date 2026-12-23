using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed slice 18 <see cref="SubtitleAppearance"/> against the C# original in
/// <c>Reference/SubtitleAppearanceReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortSubtitleAppearanceDifferentialTests
{
    private static readonly string[] Words =
    [
        "", " ", "small", "medium", "large", "xlarge", "xxlarge", "Large", "none", "box", "shadow", "outline", "Box",
        "bottom", "lower-third", "top", "Top", "sans-serif", "serif", "monospace", "Helvetica Neue", " Arial", "Arial\n",
        "a;b", "a\"b", "a'b", "a(b", "x/y", "x\\y", "a:b", "a,b", "a{b}", "\t", "\n", "#ffffff", "#FFFFFF", "#AbCdEf",
        "#abcdef\n", "#abcdef\n\n", "#abcde", "#abcdeg", "abcdefa", "#１２３４５６", "true", "TRUE", " false ", "\0true\0",
        " True ", "truE\n", "tru", "ıtrue", "true\u0000x", "0", "-5", "+42", " 17 ", "42\0", " 42",
        "9223372036854775807", "9223372036854775808", "-9223372036854775808", "1.0", "1e3", "😀", "İ", "ß", "İx",
        new string('a', 64), new string('a', 65), string.Concat(Enumerable.Repeat("😀", 32)), string.Concat(Enumerable.Repeat("😀", 33)),
    ];

    private static readonly string[] Names =
    [
        "fontSize", "fontFamily", "fontColor", "backgroundColor", "backgroundStyle", "backgroundOpacity", "textOpacity",
        "textOutline", "textOutlineColor", "position", "FontSize", "extra",
    ];

    private static string RandomText(Random random)
    {
        if (random.Next(3) > 0) return Words[random.Next(Words.Length)];
        var builder = new StringBuilder();
        var length = random.Next(0, 12);
        const string alphabet = "#aAfFgG019 -;\"'(){}:,\\/\t\n\0ıİéß😀 +";
        for (var i = 0; i < length; i++)
        {
            var at = random.Next(alphabet.Length);
            if (char.IsHighSurrogate(alphabet[at])) builder.Append(alphabet, at, 2);
            else if (char.IsLowSurrogate(alphabet[at])) builder.Append('x');
            else builder.Append(alphabet[at]);
        }
        return builder.ToString();
    }

    /// <summary>A stored property's value, in JSON.</summary>
    private static string RandomValue(Random random) => random.Next(9) switch
    {
        0 => random.Next(2) == 0 ? "true" : "false",
        1 => random.Next(-300, 300).ToString(CultureInfo.InvariantCulture),
        2 => (random.Next(2) == 0 ? random.NextInt64() : long.MinValue + random.Next(3)).ToString(CultureInfo.InvariantCulture),
        3 => random.Next(5) switch
        {
            0 => random.Next(-200, 200) + ".0",
            1 => random.Next(-200, 200) + ".5",
            2 => decimal.MaxValue.ToString(CultureInfo.InvariantCulture),
            3 => "1e300",
            _ => "3.0e1",
        },
        4 => (random.NextDouble() * 100).ToString("R", CultureInfo.InvariantCulture),
        5 => "null",
        6 => random.Next(2) == 0 ? "[\"x\"]" : "{\"x\":1}",
        _ => JsonSerializer.Serialize(RandomText(random)),
    };

    /// <summary>Stored appearances of any shape, read by today's feed and by the one that calls Rust.</summary>
    [Fact]
    public async Task FromWireMatchesReferenceOnRandomObjects()
    {
        var random = new Random(18);
        var stored = "";
        using var both = new SubtitleSettingsFeedTests.Both(_ =>
            (200, $$"""{"items":[{"key":"playback.subtitle_appearance","value":{{stored}},"scope":"profile"}],"revision":30}"""));
        foreach (var value in new[] { "null", "\"x\"", "[]", "{}", "1" })
        {
            stored = value;
            await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
        }

        for (var i = 0; i < 1000; i++)
        {
            var fields = Enumerable.Range(0, random.Next(0, 10)).Select(_ => $"\"{Names[random.Next(Names.Length)]}\":{RandomValue(random)}");
            stored = "{" + string.Join(',', fields) + "}";
            await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
        }
    }

    [Fact]
    public void SanitizedMatchesReferenceOnRandomValues()
    {
        var random = new Random(1818);
        for (var i = 0; i < 3000; i++)
        {
            var value = new SubtitleAppearance(
                (SubtitleFontSize)random.Next(-1, 6), RandomText(random), RandomText(random), random.Next(-5, 2) == 0 ? int.MinValue : random.Next(-50, 150),
                RandomText(random), (SubtitleBackgroundStyle)random.Next(-1, 5), random.Next(2) == 0 ? int.MaxValue : random.Next(-50, 150),
                random.Next(2) == 0, RandomText(random), (SubtitlePosition)random.Next(-1, 4));
            Assert.Equal(ReferenceSubtitleAppearance.Sanitized(value), value.Sanitized());
        }
    }

    [Fact]
    public void StringHelpersMatchReference()
    {
        var random = new Random(181818);
        var inputs = Words.Concat(Enumerable.Range(0, 3000).Select(_ => RandomText(random))).ToList();
        Assert.Equal(ReferenceSubtitleAppearance.Hex(null), SubtitleAppearance.Hex(null));
        Assert.Equal(ReferenceSubtitleAppearance.ValidFamily(null), SubtitleAppearance.ValidFamily(null));
        foreach (var input in inputs)
        {
            Assert.Equal(ReferenceSubtitleAppearance.Hex(input), SubtitleAppearance.Hex(input));
            Assert.Equal(ReferenceSubtitleAppearance.ValidFamily(input), SubtitleAppearance.ValidFamily(input));
            Assert.Equal(ReferenceSubtitleAppearance.Rgb(input), SubtitleAppearance.Rgb(input));
        }
        for (var i = 0; i < 500; i++)
        {
            var color = $"#{random.Next(0x1000000):x6}";
            if (random.Next(2) == 0) color = color.ToUpperInvariant();
            Assert.Equal(ReferenceSubtitleAppearance.Rgb(color), SubtitleAppearance.Rgb(color));
        }
    }

    [Fact]
    public async Task SupportsTextOpacityMatchesReference()
    {
        var revision = "";
        using var both = new SubtitleSettingsFeedTests.Both(_ => (200, $$"""{"items":[],"revision":{{revision}}}"""));
        foreach (var value in new[] { "null", "-9223372036854775808", "-1", "0", "13", "14", "15", "9223372036854775807", "\"13\"" })
        {
            revision = value;
            await both.SameAsync(feed => feed.RefreshAsync(), feed => feed.RefreshAsync());
        }
    }
}
