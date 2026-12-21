using System.Text;
using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed device naming (slice 27, docs/rust-port.md) against the C# original in
/// <c>Reference/</c>.
/// </summary>
public class RustPortDeviceNamingDifferentialTests
{
    private static readonly string[] Units =
    [
        "a", "Den", " ", "  ", "\u00A0", "\u3000", "\u0085", "\u200B", "\u180E", "\uFEFF", "\0", "\t", "é", "e\u0301", "İ", "電", "\U0001F4FA",
        "\U0001F468\u200D\U0001F469", "\uD83D", "\uDCFA", "\uFFFD", "\uFFFF",
    ];

    private static string? Name(Random random)
    {
        if (random.Next(12) == 0) return null;
        var text = new StringBuilder();
        for (var count = random.Next(8); count > 0; count--)
            text.Insert(text.Length, Units[random.Next(Units.Length)], random.Next(4) == 0 ? random.Next(70) : 1);
        return text.ToString();
    }

    // Compared as ordinal strings: a lone surrogate stays itself.
    [Fact]
    public void RandomNamesMatchReference()
    {
        Assert.Equal(ReferenceDeviceNaming.MaxUtf8Bytes, DeviceNaming.MaxUtf8Bytes);
        var random = new Random(27);
        for (var round = 0; round < 10_000; round++)
        {
            var (own, model) = (Name(random), Name(random));
            Assert.Equal(ReferenceDeviceNaming.Fitted(own), DeviceNaming.Fitted(own));
            Assert.Equal(ReferenceDeviceNaming.Choose(own, model), DeviceNaming.Choose(own, model));
        }
    }

    [Fact]
    public void EveryUtf16UnitIsTrimmedAndCountedAsDotNetDoes()
    {
        for (int unit = 0; unit <= char.MaxValue; unit++)
        {
            var name = $"{(char)unit}{new string('a', 59)}{(char)unit}b";
            Assert.Equal(ReferenceDeviceNaming.Fitted(name), DeviceNaming.Fitted(name));
        }
    }
}
