using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortLayoutHelpersDifferentialTests
{
    [Fact]
    public void AccentMarkMatchesReferenceOnRandomizedColors()
    {
        string?[] edgeCases =
        [
            null, "", "#", "#1", "#12", "#123", "#1234", "#12345", "#123456", "#1234567",
            "#000", "#fff", "#FFF", "#000000", "#FFFFFF", "#808080", "#112233", "#2BB3E8",
            " #123", "#123 ", "#+12", "#-12", "#XYZ", "#12G456", "112233",
        ];

        foreach (var value in edgeCases)
        {
            Assert.Equal(AccentMarkReference.Parse(value), AccentMark.Parse(value));
            Assert.Equal(AccentMarkReference.FromServerColor(value), AccentMark.FromServerColor(value));
            Assert.Equal(AccentMarkReference.TextFromServerColor(value), AccentMark.TextFromServerColor(value));
        }

        var rng = new Random(20261208);
        for (int i = 0; i < 2_000; i++)
        {
            string hex = rng.Next(3) == 0
                ? $"#{rng.Next(0x1000):X3}"
                : $"#{rng.Next(0x1000000):X6}";
            if (rng.Next(2) == 0) hex = hex.ToLowerInvariant();
            Assert.Equal(AccentMarkReference.Parse(hex), AccentMark.Parse(hex));
            Assert.Equal(AccentMarkReference.FromServerColor(hex), AccentMark.FromServerColor(hex));
            Assert.Equal(AccentMarkReference.TextFromServerColor(hex), AccentMark.TextFromServerColor(hex));
            Assert.True(1.05 / (AccentMarkReference.Luminance(AccentMark.BackdropFromServerColor(hex)) + 0.05) >= 4.5, hex);
        }
    }
}
