using System.Text;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions.Serialization;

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

    private static UntypedNode RandomNode(Random random) => random.Next(9) switch
    {
        0 => new UntypedBoolean(random.Next(2) == 0),
        1 => new UntypedInteger(random.Next(-300, 300)),
        2 => new UntypedLong(random.Next(2) == 0 ? random.NextInt64() : long.MinValue + random.Next(3)),
        3 => new UntypedDecimal(random.Next(4) switch
        {
            0 => random.Next(-200, 200),
            1 => random.Next(-200, 200) + 0.5m,
            2 => decimal.MaxValue,
            _ => 30.0m,
        }),
        4 => new UntypedDouble(random.NextDouble() * 100),
        5 => new UntypedNull(),
        6 => new UntypedArray(new UntypedNode[] { new UntypedString("x") }),
        _ => new UntypedString(RandomText(random)),
    };

    [Fact]
    public void FromWireMatchesReferenceOnRandomObjects()
    {
        var random = new Random(18);
        UntypedNode?[] fixedNodes = [null, new UntypedNull(), new UntypedString("x"), new UntypedArray(Array.Empty<UntypedNode>()), new UntypedObject(new Dictionary<string, UntypedNode>())];
        foreach (var node in fixedNodes)
            Assert.Equal(ReferenceSubtitleAppearance.FromWire(node), SubtitleAppearance.FromWire(node));

        for (var i = 0; i < 3000; i++)
        {
            var fields = new Dictionary<string, UntypedNode>();
            var count = random.Next(0, 10);
            for (var j = 0; j < count; j++) fields[Names[random.Next(Names.Length)]] = RandomNode(random);
            var node = new UntypedObject(fields);
            Assert.Equal(ReferenceSubtitleAppearance.FromWire(node), SubtitleAppearance.FromWire(node));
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
    public void SupportsTextOpacityMatchesReference()
    {
        long?[] revisions = [null, long.MinValue, -1, 0, 13, 14, 15, long.MaxValue];
        foreach (var revision in revisions)
            Assert.Equal(ReferenceSubtitleAppearance.SupportsTextOpacity(revision), SubtitleAppearance.SupportsTextOpacity(revision));
    }
}
