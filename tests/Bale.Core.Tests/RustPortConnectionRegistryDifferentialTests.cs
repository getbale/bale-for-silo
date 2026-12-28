using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing <see cref="ServerAddress"/> against the C# original in
/// <c>Reference/ConnectionRegistryReference.cs</c> (docs/rust-port.md). The saved list has no C# to compare any more: a run of
/// its original is recorded in native/bale-core/tests/fixtures/saved-server-changes.json.
/// </summary>
public class RustPortConnectionRegistryDifferentialTests
{
    [Fact]
    public void ServerAddressMatchesReferenceOnRandomAndEdgeInputs()
    {
        string?[] cases =
        [
            null, "", "   ", "silo.example.com", "SILO.EXAMPLE.COM", "  https://EXAMPLE.com:443/silo/  ",
            "http://EXAMPLE.com:80/", "http://192.168.1.10:8080", "http://192.168.1.10:8080/Prefix/",
            "https://[::1]:8443/app/", "http://[::1]:80/", "https://[::1]:443/", "ftp://example.com",
            "https://", "http://", "https://example.com:8443/A/B/?q=1#frag", "example.com/a/b///",
            "HTTP://ExAmPlE.CoM:8090/Media", "https://user:pass@EXAMPLE.com:443/silo/",
            "https://example.com:/silo", "https://example.com:65535", "https://example.com:65536",
            "https://example.com:abc", "https://bad host.com", "https://[]/",
        ];

        foreach (var input in cases)
        {
            var expectedOk = ReferenceServerAddress.TryParse(input, out var expectedUri);
            var actualOk = ServerAddress.TryParse(input, out var actualUri);
            Assert.Equal(expectedOk, actualOk);
            if (expectedOk)
            {
                Assert.Equal(ReferenceServerAddress.ToBaseUrl(expectedUri), ServerAddress.ToBaseUrl(actualUri));
                Assert.Equal(ReferenceServerAddress.IdFor(expectedUri), BaleCoreConnection.IdFor(actualUri.ToString()));
                var server = new SavedServer(BaleCoreConnection.IdFor(actualUri.ToString()), ServerAddress.ToBaseUrl(actualUri));
                Assert.Equal(ReferenceServerAddress.DisplayName(server), server.DisplayName);
            }
        }
    }
}
