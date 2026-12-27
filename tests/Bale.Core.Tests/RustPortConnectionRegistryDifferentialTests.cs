using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing <see cref="ServerAddress"/> and <see cref="ConnectionSpeedNotice"/> against the C# originals in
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

    [Fact]
    public void ConnectionSpeedNoticesMatchReferenceOnRandomInputs()
    {
        var rng = new Random(20261207);
        var baseNow = new DateTimeOffset(2026, 11, 17, 20, 0, 0, TimeSpan.Zero);
        ConnectionSpeedReport?[] reports = [null, ConnectionSpeedReport.Accepted, ConnectionSpeedReport.Refused, ConnectionSpeedReport.TransportFailure];

        for (var i = 0; i < 400; i++)
        {
            var now = baseNow.AddSeconds(rng.Next(-1000, 1000));

            var mediaActive = rng.Next(4) == 0;
            ConnectionSpeedTestOutcome? outcome = rng.Next(4) switch
            {
                0 => null,
                1 => new ConnectionSpeedTestOutcome(null, TimeSpan.FromSeconds(rng.Next(1, 120))),
                2 => new ConnectionSpeedTestOutcome(null),
                _ => new ConnectionSpeedTestOutcome(new ConnectionSpeedResult(48_000, false, 10_000_000, 2_000)),
            };
            var report = reports[rng.Next(reports.Length)];
            var expectedNotice = ReferenceConnectionSettings.NoticeForTest(mediaActive, outcome, report, now);
            var actualNotice = ConnectionSpeedNotice.ForTest(mediaActive, outcome, report, now);
            Assert.Equal(expectedNotice, actualNotice);
        }
    }
}
