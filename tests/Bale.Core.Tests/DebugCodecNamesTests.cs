using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugCodecNamesTests
{
    private static DebugCodecNames Names() => new(
    [
        ("34363248-0000-0010-8000-00aa00389b71", "H264"),
        ("31435641-0000-0010-8000-00aa00389b71", "H264"),
        ("00000001-0000-0010-8000-00aa00389b71", "PCM"),
        ("00000003-0000-0010-8000-00aa00389b71", "PCM"),
        ("e06d802c-db46-11cf-b4d1-00805f6cbbea", "AC3"),
        ("a7fb87af-2d02-42fb-a4d4-05cd93843bdd", "EAC3"),
        ("00002001-0000-0010-8000-00aa00389b71", "DTS"),
        ("eb27cec4-163e-4ca3-8b74-8e25f91b517e", "TrueHD/MLP"),
        ("20504c4d-0000-0010-8000-00aa00389b71", "TrueHD/MLP"),
    ]);

    [Fact]
    public void KnownGuidsAreMatchedAcrossCaseAndBracesWithoutLosingTheRawValue()
    {
        const string raw = "{EB27CEC4-163E-4CA3-8B74-8E25F91B517E}";
        Assert.Equal($"TrueHD/MLP [{raw}]", Names().Describe(raw));
    }

    [Theory]
    [InlineData("dc3ad569-9b62-4fdb-9437-6e6e798ebfa6")]
    [InlineData("future-subtype")]
    [InlineData("0000000c-0cea-0010-8000-00aa00389b71")]
    public void UnknownAndEncodedOutputSubtypesStayRaw(string raw)
    {
        Assert.Equal(raw, Names().Describe(raw));
    }

    [Fact]
    public void Av1UsesItsGuidWithoutRequiringANewerUwpProjection()
    {
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "DebugServer.Playtest.cs.txt"));
        Assert.Contains("(\"31305641-0000-0010-8000-00aa00389b71\", \"AV1\")", source);
        Assert.DoesNotContain("CodecSubtypes.VideoFormatAv1", source);
    }
}
