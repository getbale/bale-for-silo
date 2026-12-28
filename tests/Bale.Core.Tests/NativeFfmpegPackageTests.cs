using System.Text.Json;
using System.Xml.Linq;

namespace Bale.Core.Tests;

public class NativeFfmpegPackageTests
{
    [Theory]
    [InlineData("ffmpeg-native.json", "FFmpegInteropX.UWP.FFmpeg", "9.1.0-bale.dav1d.1.5.5.p2")]
    [InlineData("ffmpeginteropx-wrapper.json", "FFmpegInteropX.UWP.Lib", "2.1.0-bale.149")]
    public void ExactReferenceAndBothLockEntriesMatchTheReviewedAsset(string pinFile, string packageId, string expectedVersion)
    {
        using var pin = JsonDocument.Parse(Read(pinFile));
        var version = pin.RootElement.GetProperty("version").GetString();
        Assert.Equal(expectedVersion, version);
        Assert.Matches("^[0-9a-f]{64}$", pin.RootElement.GetProperty("sha256").GetString()!);
        var project = XDocument.Parse(Read("Bale.Xbox.csproj.txt"));
        var native = project.Descendants("PackageReference").Single(package => package.Attribute("Include")!.Value == packageId);
        Assert.Equal($"[{version}]", native.Attribute("Version")!.Value);
        Assert.Equal("true", native.Attribute("GeneratePathProperty")!.Value);
        using var packages = JsonDocument.Parse(Read("Bale.Xbox.packages.lock.json"));
        var entries = packages.RootElement.GetProperty("dependencies").EnumerateObject()
            .Select(framework => framework.Value.GetProperty(packageId)).ToArray();
        Assert.Equal(2, entries.Length);
        Assert.All(entries, entry =>
        {
            Assert.Equal(version, entry.GetProperty("resolved").GetString());
            Assert.Equal($"[{version}, {version}]", entry.GetProperty("requested").GetString());
            Assert.Equal(pin.RootElement.GetProperty("nuget_content_hash").GetString(), entry.GetProperty("contentHash").GetString());
        });
    }

    [Fact]
    public void PinsRetainTheReviewedDav1dAndWrapperReleaseProvenance()
    {
        using var native = JsonDocument.Parse(Read("ffmpeg-native.json"));
        Assert.Equal("1.5.5", native.RootElement.GetProperty("dav1d_version").GetString());
        Assert.Equal("6c7bee685677fd997a431302be4fea8ea4017606", native.RootElement.GetProperty("dav1d_commit").GetString());
        using var wrapper = JsonDocument.Parse(Read("ffmpeginteropx-wrapper.json"));
        Assert.Equal("wrapper-ffmpeginteropx-2.1.0-bale.149", wrapper.RootElement.GetProperty("release_tag").GetString());
        Assert.Equal("3037ca212ae7a780b331e3f7015e03a8f47c2ed6a057501744122ffe847909d2", wrapper.RootElement.GetProperty("sha256").GetString());
        Assert.Equal("M9yiAOSAQtlMW1CMcVU/hJ0pbURS8UEclJycuO/GmIe07lF8RCxfYEq5+06Jf7soXXS/liHcPk3HZIDJCv72ig==", wrapper.RootElement.GetProperty("nuget_content_hash").GetString());
        Assert.Equal("getbale/bale-ffmpeginteropx", wrapper.RootElement.GetProperty("release_repository").GetString());
        Assert.Equal("1470d30abf87e254eacfa5b00bc342857d69dbe2", wrapper.RootElement.GetProperty("source_commit").GetString());
    }

    [Fact]
    public void BothForkIdsAreMappedOnlyToTheLocalFeed()
    {
        var config = XDocument.Parse(Read("NuGet.Config"));
        var mappings = config.Descendants("packageSource").ToArray();
        var native = mappings.Single(source => source.Attribute("key")!.Value == "bale-native");
        Assert.Equal(new[] { "FFmpegInteropX.UWP.FFmpeg", "FFmpegInteropX.UWP.Lib" },
            native.Elements("package").Select(package => package.Attribute("pattern")!.Value).ToArray());
        Assert.Equal("*", Assert.Single(mappings.Single(source => source.Attribute("key")!.Value == "nuget.org").Elements("package")).Attribute("pattern")!.Value);
        Assert.Equal(2, mappings.Length);
        Assert.Contains(config.Descendants("add"), source => source.Attribute("key")?.Value == "bale-native"
            && source.Attribute("value")?.Value == ".cache/ffmpeg-native");
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
