using System.Globalization;
using System.Text;
using Bale.Core.Auth;
using Bale.Core.Native;
using Bale.Core.Profiles;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing slice 24's device codes with the C# original in <c>Reference/</c> (docs/rust-port.md). The
/// profile form's cases are recorded for Rust's own tests (native/bale-core/tests/fixtures).
/// </summary>
public class RustPortProfilesDifferentialTests
{
    private static readonly string[] Words =
    [
        "", " ", "\u3000", "Alice", " alice ", "ALICE\u00a0", "İ", "i", "ı", "I", "ſ", "s", "S", "ß", "SS", "ᾳ", "ᾼ", "Σ", "ς", "σ",
        "e\u0301", "é", "É", "😀", "𐐨", "𐐀", "\uffff", "a:b", "PG", "G", "R", "TV-Y7", "1", "2", "B", "b", "initials",
        "identicon", "fun-emoji", "pixel-art-neutral", "preset:dicebear:fun-emoji:a:b", " PRESET:DiceBear: identicon : x ",
        "preset:dicebear:initials:Al", "preset:dicebear::x", "preset:dicebear:a", "preſet:dicebear:a:b", "/stored.png",
        "4821-7730", "ab-cd ef gh", "１２３４５６７８", "😀1234567", "ǆ2345678", "https://a.b/x/", "HTTPS://a.b//", "httpſ://a.b", "http://a.b/",
        " https://a.b/x?code=1?2 ", "https://", "https:///", "?", "/",
    ];

    private static string Text(Random random)
    {
        if (random.Next(4) > 0) return Words[random.Next(Words.Length)];
        var text = new StringBuilder();
        for (var count = random.Next(1, 4); count > 0; count--) text.Append(Words[random.Next(Words.Length)]);
        return text.ToString();
    }

    private static string? Maybe(Random random) => random.Next(4) == 0 ? null : Text(random);

    [Fact]
    public void DeviceCodesMatchReference()
    {
        var random = new Random(24242424);
        for (var round = 0; round < 5000; round++)
        {
            var (text, uri) = (Text(random), Maybe(random));
            Assert.Equal(ReferenceDeviceCodeFormat.Normalize(text), DeviceCodeFormat.Normalize(text));
            Assert.Equal(ReferenceDeviceCodeFormat.Display(text), DeviceCodeFormat.Display(text));
            Assert.Equal(ReferenceDeviceCodeFormat.ActivateText(uri, text), DeviceCodeFormat.ActivateText(uri, text));
        }
    }

    /// <summary>
    /// A character whose casing the runtime takes from an ICU newer than its own character data: which answer it
    /// gives then depends on the machine, so it is no reference.
    /// </summary>
    private static bool NewerThanDotNet(string cased) =>
        CharUnicodeInfo.GetUnicodeCategory(cased, 0) == UnicodeCategory.OtherNotAssigned;

    [Fact]
    public void NormalizeMatchesDotNetOverTheWholeBmp()
    {
        var text = new string(Enumerable.Range(0, 0x10000).Select(unit => (char)unit)
            .Where(unit => !char.IsSurrogate(unit) && !NewerThanDotNet(char.ToUpperInvariant(unit).ToString())).ToArray());
        Assert.Equal(ReferenceDeviceCodeFormat.Normalize(text), DeviceCodeFormat.Normalize(text));
        Assert.Equal(ReferenceDeviceCodeFormat.Normalize("a😀b𐐨c"), DeviceCodeFormat.Normalize("a😀b𐐨c"));
    }
}
