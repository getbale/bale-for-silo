using Bale.Core.Connection;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed slice 13 types (<see cref="ServerAddress"/>,
/// <see cref="SavedServerRegistry"/>, <see cref="ConnectionSettings"/>) against the C# originals in
/// <c>Reference/ConnectionRegistryReference.cs</c> (docs/rust-port.md).
/// </summary>
public class RustPortConnectionRegistryDifferentialTests
{
    private sealed class MemoryStorage : ISavedServerStorage
    {
        public string? Json;
        public string? Read() => Json;
        public void Write(string json) => Json = json;
    }

    private sealed class FakeTime(DateTimeOffset now) : TimeProvider
    {
        private DateTimeOffset _now = now;
        public override DateTimeOffset GetUtcNow() => _now;
        public void Advance(TimeSpan by) => _now += by;
    }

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
                Assert.Equal(ReferenceServerAddress.IdFor(expectedUri), SavedServerRegistry.IdFor(actualUri));
                var server = new SavedServer(SavedServerRegistry.IdFor(actualUri), ServerAddress.ToBaseUrl(actualUri));
                Assert.Equal(ReferenceServerAddress.DisplayName(server), server.DisplayName);
                Assert.Equal(ReferenceServerAddress.HostLabel(server), server.HostLabel);
            }
        }
    }

    [Fact]
    public void ConnectionSettingsMatchesReferenceOnRandomInputs()
    {
        var rng = new Random(20261207);
        var baseNow = new DateTimeOffset(2026, 11, 17, 20, 0, 0, TimeSpan.Zero);
        TimeZoneInfo[] zones =
        [
            TimeZoneInfo.Utc,
            TimeZoneInfo.CreateCustomTimeZone("tz-m5", TimeSpan.FromHours(-5), "m5", "m5"),
            TimeZoneInfo.CreateCustomTimeZone("tz-p9", TimeSpan.FromHours(9), "p9", "p9"),
        ];
        string?[] transports = [null, "", "wifi", "ethernet", "cellular", "vpn", "WIFI"];
        BufferingQualityMode[] modes = [BufferingQualityMode.Always, BufferingQualityMode.Ask, BufferingQualityMode.Never];
        ConnectionSpeedReport?[] reports = [null, ConnectionSpeedReport.Accepted, ConnectionSpeedReport.Refused, ConnectionSpeedReport.TransportFailure];

        for (var i = 0; i < 400; i++)
        {
            var mode = new BufferingQualitySetting(modes[rng.Next(modes.Length)], Supported: rng.Next(2) == 0);
            var zone = zones[rng.Next(zones.Length)];
            var now = baseNow.AddSeconds(rng.Next(-1000, 1000));

            ConnectionStateV2? connection = rng.Next(5) == 0 ? null : new ConnectionStateV2
            {
                Probe = rng.Next(2) == 0 ? null : new ConnectionProbeV2(
                    rng.Next(50, 250_000),
                    rng.Next(2) == 0,
                    rng.Next(5) == 0 ? default : now.AddSeconds(-rng.Next(-600, 30 * 86400)),
                    transports[rng.Next(transports.Length)]),
                PlaybackSample = rng.Next(2) == 0 ? null : new ConnectionSampleV2(
                    rng.Next(50, 250_000),
                    rng.Next(5) == 0 ? default : now.AddSeconds(-rng.Next(-600, 30 * 86400))),
                LearnedLimit = rng.Next(2) == 0 ? null : new ConnectionLearnedLimitV2(
                    rng.Next(50, 250_000),
                    rng.Next(5) == 0 ? default : now.AddDays(-rng.Next(0, 365)).AddHours(rng.Next(-12, 12)),
                    null),
                AutoBudgetKbps = rng.Next(2) == 0 ? null : rng.Next(100, 200_000),
            };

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

            var checkTime = now.AddMilliseconds(rng.Next(0, 130_000));
            if (expectedNotice is not null)
            {
                Assert.Equal(ReferenceConnectionSettings.NoticeText(expectedNotice, checkTime), actualNotice!.Text(checkTime));
            }

            var offered = rng.Next(2) == 0;
            var metered = rng.Next(2) == 0;
            var testing = rng.Next(2) == 0;
            var expectedView = ReferenceConnectionSettings.Build(mode, connection, offered, metered, testing, expectedNotice, checkTime, zone);
            var actualView = ConnectionSettings.Build(mode, connection, offered, metered, testing, actualNotice, checkTime, zone);
            Assert.Equal(expectedView, actualView);
        }
    }

    [Fact]
    public void SavedServerRegistryMatchesReferenceAcrossRandomOperationStreams()
    {
        var rng = new Random(20261208);
        Uri[] servers =
        [
            new("https://alpha.example.com"),
            new("https://beta.example.com/silo"),
            new("http://192.0.2.10:8090"),
            new("https://gamma.example.com:8443"),
        ];
        string?[] names = [null, "", "  ", "Home", "  Living Room  ", "Media Box"];
        string?[] userIds = [null, "u-1", "u-2", "u-3"];
        string?[] usernames = [null, "", "alex", "ALEX", "sam", "robin"];

        var refTime = new FakeTime(DateTimeOffset.FromUnixTimeMilliseconds(10_000));
        var actTime = new FakeTime(DateTimeOffset.FromUnixTimeMilliseconds(10_000));
        var refReg = new ReferenceSavedServerRegistry(new MemoryStorage(), refTime);
        var actReg = new SavedServerRegistry(new MemoryStorage(), time: actTime);

        for (var step = 0; step < 300; step++)
        {
            var advance = TimeSpan.FromMilliseconds(rng.Next(0, 500));
            refTime.Advance(advance);
            actTime.Advance(advance);

            var op = rng.Next(10);
            var snap = refReg.Snapshot;

            switch (op)
            {
                case 0:
                {
                    var srv = servers[rng.Next(servers.Length)];
                    var name = names[rng.Next(names.Length)];
                    refReg.AddAndActivate(srv, name);
                    actReg.AddAndActivate(srv, name);
                    break;
                }
                case 1 when snap.Entries.Length > 0:
                {
                    var id = snap.Entries[rng.Next(snap.Entries.Length)].Id;
                    refReg.Activate(id);
                    actReg.Activate(id);
                    break;
                }
                case 2 when snap.Entries.Length > 0:
                {
                    var srv = snap.Entries[rng.Next(snap.Entries.Length)];
                    var srvAccounts = snap.Accounts.Where(a => a.ServerId == srv.Id).ToArray();
                    string? acctId = srvAccounts.Length > 0 && rng.Next(2) == 0 ? srvAccounts[rng.Next(srvAccounts.Length)].Id : null;
                    refReg.ActivateAccount(srv.Id, acctId);
                    actReg.ActivateAccount(srv.Id, acctId);
                    break;
                }
                case 3 when snap.Entries.Length > 0:
                {
                    var srv = snap.Entries[rng.Next(snap.Entries.Length)];
                    var name = names[rng.Next(names.Length)];
                    Assert.Equal(refReg.Rename(srv.Id, name), actReg.Rename(srv.Id, name));
                    break;
                }
                case 4 when snap.ActiveServerId is not null:
                {
                    var uid = userIds[rng.Next(userIds.Length)];
                    var uname = usernames[rng.Next(usernames.Length)];
                    var actAcct = actReg.AdoptSignIn(uid, uname);
                    var refAcct = refReg.AdoptSignIn(uid, uname, actAcct.Id);
                    Assert.Equal(refAcct, actAcct);
                    break;
                }
                case 5 when snap.Accounts.Length > 0:
                {
                    var acct = snap.Accounts[rng.Next(snap.Accounts.Length)];
                    refReg.MarkNeedsSignIn(acct.Id);
                    actReg.MarkNeedsSignIn(acct.Id);
                    break;
                }
                case 6 when snap.Accounts.Length > 0:
                {
                    var acct = snap.Accounts[rng.Next(snap.Accounts.Length)];
                    var count = rng.Next(0, 5);
                    Assert.Equal(refReg.RecordProfileCount(acct.Id, count), actReg.RecordProfileCount(acct.Id, count));
                    break;
                }
                case 7 when snap.Accounts.Length > 0:
                {
                    var acct = snap.Accounts[rng.Next(snap.Accounts.Length)];
                    var removeSrv = rng.Next(3) == 0;
                    Assert.Equal(refReg.RemoveAccount(acct.Id, removeSrv), actReg.RemoveAccount(acct.Id, removeSrv));
                    break;
                }
                case 8 when snap.Entries.Length > 0:
                {
                    var srv = snap.Entries[rng.Next(snap.Entries.Length)];
                    Assert.Equal(refReg.Remove(srv.Id), actReg.Remove(srv.Id));
                    break;
                }
                case 9:
                {
                    Assert.Equal(refReg.RemoveAccountlessServers(), actReg.RemoveAccountlessServers());
                    break;
                }
            }

            AssertStatesEqual(refReg.Snapshot, actReg.Snapshot);
            Assert.Equal(refReg.Sorted, actReg.Sorted);
            Assert.Equal(refReg.Groups.Count, actReg.Groups.Count);
            for (var g = 0; g < refReg.Groups.Count; g++)
            {
                Assert.Equal(refReg.Groups[g].Server, actReg.Groups[g].Server);
                Assert.Equal(refReg.Groups[g].Accounts, actReg.Groups[g].Accounts);
            }
            var selReq = rng.Next(2) == 0;
            Assert.Equal(refReg.Route(selReq, a => a.Id.Length % 2 == 0), actReg.Route(selReq, a => a.Id.Length % 2 == 0));
        }
    }

    private static void AssertStatesEqual(SavedServerState expected, SavedServerState actual)
    {
        Assert.Equal(expected.ActiveServerId, actual.ActiveServerId);
        Assert.Equal(expected.ActiveAccountId, actual.ActiveAccountId);
        Assert.Equal(expected.Entries, actual.Entries);
        Assert.Equal(expected.Accounts, actual.Accounts);
        Assert.Equal(expected.ApprovedHttpOrigins, actual.ApprovedHttpOrigins);
    }
}
