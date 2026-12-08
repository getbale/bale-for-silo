using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests.Reference;

/// <summary>C# originals for slice 13 (docs/rust-port.md) kept for differential testing.</summary>
internal static class ReferenceServerAddress
{
    public static bool TryParse(string? input, out Uri address)
    {
        address = null!;
        var text = input?.Trim();
        if (string.IsNullOrEmpty(text))
        {
            return false;
        }

        if (!text!.Contains("://"))
        {
            text = "https://" + text;
        }

        if (!Uri.TryCreate(text, UriKind.Absolute, out var parsed)
            || (parsed.Scheme != Uri.UriSchemeHttps && parsed.Scheme != Uri.UriSchemeHttp)
            || string.IsNullOrEmpty(parsed.Host))
        {
            return false;
        }

        var path = parsed.AbsolutePath.TrimEnd('/');
        address = new Uri(parsed.GetLeftPart(UriPartial.Authority) + path);
        return true;
    }

    public static string ToBaseUrl(Uri address) => address.ToString().TrimEnd('/');

    public static string IdFor(Uri server) => Convert.ToBase64String(Encoding.UTF8.GetBytes(ToBaseUrl(server)))
        .TrimEnd('=').Replace('+', '-').Replace('/', '_');

    public static string DisplayName(SavedServer s) => !string.IsNullOrWhiteSpace(s.UserOverrideName) ? s.UserOverrideName
        : !string.IsNullOrWhiteSpace(s.FetchedName) ? s.FetchedName : new Uri(s.Url).Authority;

    public static string HostLabel(SavedServer s) => s.Url.Contains("://", StringComparison.Ordinal)
        ? s.Url[(s.Url.IndexOf("://", StringComparison.Ordinal) + 3)..].TrimEnd('/')
        : s.Url.TrimEnd('/');

    public static string AccountDisplayName(SavedAccount a) =>
        string.IsNullOrWhiteSpace(a.Username) ? "Account" : a.Username;
}

internal static class ReferenceConnectionSettings
{
    public static ConnectionSpeedNotice? NoticeForTest(bool mediaActive, ConnectionSpeedTestOutcome? outcome,
        ConnectionSpeedReport? report, DateTimeOffset now)
    {
        if (mediaActive) return new(ConnectionSpeedNoticeKind.StopPlayback);
        if (outcome is null) return new(ConnectionSpeedNoticeKind.Failed);
        if (outcome.RetryAfter is { } wait) return new(ConnectionSpeedNoticeKind.TryAgain, now + wait);
        if (outcome.Result is null) return new(ConnectionSpeedNoticeKind.Failed);
        return report == ConnectionSpeedReport.Accepted ? null : new(ConnectionSpeedNoticeKind.NotSaved);
    }

    public static string? NoticeText(ConnectionSpeedNotice notice, DateTimeOffset now) => notice.Kind switch
    {
        ConnectionSpeedNoticeKind.TryAgain => notice.RetryUntil is { } until && until > now
            ? Count((int)Math.Ceiling((until - now).TotalSeconds), "Try again in {0} second", "Try again in {0} seconds")
            : null,
        ConnectionSpeedNoticeKind.StopPlayback => "Stop playback before testing, then try again.",
        ConnectionSpeedNoticeKind.NotSaved => "Couldn’t save the speed test. Try again.",
        _ => "Couldn’t measure the connection speed. Try again.",
    };

    public static ConnectionSettingsView Build(BufferingQualitySetting mode, ConnectionStateV2? connection, bool offered,
        bool metered, bool testing, ConnectionSpeedNotice? notice, DateTimeOffset now, TimeZoneInfo zone)
    {
        var limit = connection?.LearnedLimit;
        var never = mode.Value == BufferingQualityMode.Never;
        var budget = metered || (never && limit is not null) ? null : connection?.AutoBudgetKbps;
        return new(
            mode.Supported,
            BufferingQualityModes.Label(mode.Value),
            limit is null || never ? null : LearnedLimitLabel(limit, zone),
            offered,
            metered,
            testing ? ConnectionSettings.Testing : ConnectionSettings.Test,
            metered ? null : SpeedLine(connection, now),
            metered ? null : notice is null ? null : NoticeText(notice, now),
            budget is { } kbps ? $"Auto plays videos up to {ConnectionSpeedPolicy.FormatRate(kbps)} without converting them." : null);
    }

    public static string SpeedLine(ConnectionStateV2? connection, DateTimeOffset now)
    {
        if (connection?.Probe is { } probe)
        {
            var rate = ConnectionSpeedPolicy.FormatRate(probe.Kbps);
            var ago = Age(probe.MeasuredAt, now);
            var network = Transport(probe.Transport);
            var shown = probe.LowerBound ? "Faster than " + rate : rate;
            return ago is null ? $"{shown} · measured on {network}" : $"{shown} · measured {ago} on {network}";
        }
        if (connection?.PlaybackSample is { } sample)
        {
            var rate = ConnectionSpeedPolicy.FormatRate(sample.Kbps);
            var ago = Age(sample.MeasuredAt, now);
            return ago is null ? $"Faster than {rate} · seen during playback" : $"Faster than {rate} · seen during playback {ago}";
        }
        return ConnectionSettings.NotMeasured;
    }

    public static string LearnedLimitLabel(ConnectionLearnedLimitV2 limit, TimeZoneInfo zone)
    {
        var rate = ConnectionSpeedPolicy.FormatRate(limit.Kbps);
        if (limit.ObservedAt == default) return $"Limited to {rate} after buffering";
        var day = TimeZoneInfo.ConvertTime(limit.ObservedAt, zone).ToString("MMM d", CultureInfo.InvariantCulture);
        return $"Limited to {rate} after buffering on {day}";
    }

    public static string? Age(DateTimeOffset measuredAt, DateTimeOffset now)
    {
        if (measuredAt == default) return null;
        var minutes = (long)Math.Max(0, (now - measuredAt).TotalMinutes);
        return minutes switch
        {
            < 1 => "just now",
            < 60 => Count((int)minutes, "{0} minute ago", "{0} minutes ago"),
            < 24 * 60 => Count((int)(minutes / 60), "{0} hour ago", "{0} hours ago"),
            _ => Count((int)Math.Min(minutes / (24 * 60), int.MaxValue), "{0} day ago", "{0} days ago"),
        };
    }

    public static string Transport(string? transport) => transport switch
    {
        "wifi" => "Wi-Fi",
        "ethernet" => "Ethernet",
        "cellular" => "cellular",
        _ => "this connection",
    };

    public static string Count(int count, string one, string other) =>
        string.Format(CultureInfo.InvariantCulture, count == 1 ? one : other, count);
}

internal sealed class ReferenceSavedServerRegistry
{
    private readonly ISavedServerStorage _storage;
    private readonly TimeProvider _time;
    private SavedServerState _state;

    public ReferenceSavedServerRegistry(ISavedServerStorage storage, TimeProvider time)
    {
        _storage = storage;
        _time = time;
        if (storage.Read() is { } json)
        {
            _state = JsonSerializer.Deserialize<SavedServerState>(json)!;
            return;
        }
        _state = new([], [], null, null, []);
        storage.Write(JsonSerializer.Serialize(_state));
    }

    public SavedServerState Snapshot => _state with
    {
        Entries = [.. _state.Entries],
        Accounts = [.. _state.Accounts],
        ApprovedHttpOrigins = [.. _state.ApprovedHttpOrigins],
    };

    public IReadOnlyList<SavedServer> Sorted => Order(_state);

    public IReadOnlyList<SavedAccount> AccountsOn(string serverId) =>
        [.. _state.Accounts.Where(a => a.ServerId == serverId).OrderBy(a => a.AddedAtEpochMs)];

    public IReadOnlyList<AccountServerGroup> Groups =>
        [.. Order(_state).Select(s => new AccountServerGroup(s, [.. _state.Accounts.Where(a => a.ServerId == s.Id).OrderBy(a => a.AddedAtEpochMs)]))];

    public void AddAndActivate(Uri server, string? name = null, string? verifiedServerId = null)
    {
        var id = ReferenceServerAddress.IdFor(server);
        var old = _state.Entries.FirstOrDefault(s => s.Id == id);
        var entry = (old ?? new SavedServer(id, ReferenceServerAddress.ToBaseUrl(server))) with
        {
            FetchedName = name ?? old?.FetchedName,
            VerifiedServerId = verifiedServerId ?? old?.VerifiedServerId,
            LastUsedAtEpochMs = Now(),
        };
        var state = _state with { Entries = [.. _state.Entries.Where(s => s.Id != id), entry], ActiveServerId = id };
        Commit(state with { ActiveAccountId = CurrentAccountOf(state, id)?.Id });
    }

    public void Activate(string id)
    {
        if (!_state.Entries.Any(s => s.Id == id)) throw new ArgumentException("Saved server was not found.");
        ActivateLocked(id, CurrentAccountOf(_state, id)?.Id);
    }

    public void ActivateAccount(string serverId, string? accountId)
    {
        if (!_state.Entries.Any(s => s.Id == serverId)) throw new ArgumentException("Saved server was not found.");
        if (accountId is not null && !_state.Accounts.Any(a => a.Id == accountId && a.ServerId == serverId))
            throw new ArgumentException("Saved account was not found.");
        ActivateLocked(serverId, accountId);
    }

    private void ActivateLocked(string serverId, string? accountId)
    {
        var now = Now();
        Commit(_state with
        {
            Entries = [.. _state.Entries.Select(s => s.Id == serverId ? s with { LastUsedAtEpochMs = now } : s)],
            Accounts = [.. _state.Accounts.Select(a => a.Id == accountId ? a with { LastUsedAtEpochMs = now } : a)],
            ActiveServerId = serverId,
            ActiveAccountId = accountId,
        });
    }

    public bool Rename(string serverId, string? name)
    {
        var trimmed = string.IsNullOrWhiteSpace(name) ? null : name.Trim();
        if (!_state.Entries.Any(s => s.Id == serverId)) return false;
        Commit(_state with { Entries = [.. _state.Entries.Select(s => s.Id == serverId ? s with { UserOverrideName = trimmed } : s)] });
        return true;
    }

    public bool RecordProfileCount(string accountId, int count)
    {
        if (_state.Accounts.FirstOrDefault(a => a.Id == accountId) is not { } account || account.ProfileCount == count) return false;
        Commit(_state with { Accounts = [.. _state.Accounts.Select(a => a.Id == accountId ? a with { ProfileCount = count } : a)] });
        return true;
    }

    public SavedAccount AdoptSignIn(string? serverUserId, string? username, string newId)
    {
        var server = _state.Entries.FirstOrDefault(s => s.Id == _state.ActiveServerId)
            ?? throw new InvalidOperationException("Sign-in needs an active server.");
        var accounts = _state.Accounts.Where(a => a.ServerId == server.Id).ToArray();
        var open = accounts.FirstOrDefault(a => a.Id == _state.ActiveAccountId);
        var match = accounts.FirstOrDefault(a => SameUser(a, serverUserId, username) == true)
            ?? (open is not null && SameUser(open, serverUserId, username) != false ? open : null);
        var now = Now();
        SavedAccount account;
        var entries = _state.Entries;
        if (match is not null)
        {
            account = match with
            {
                ServerUserId = serverUserId ?? match.ServerUserId,
                Username = string.IsNullOrWhiteSpace(username) ? match.Username : username,
                NeedsSignIn = false,
                LastUsedAtEpochMs = now,
            };
        }
        else
        {
            account = new SavedAccount(newId, server.Id, $"{server.Url}#{newId}", serverUserId,
                string.IsNullOrWhiteSpace(username) ? null : username, AddedAtEpochMs: now, LastUsedAtEpochMs: now,
                AdoptsLegacyData: server.LegacyDataUnclaimed);
            if (server.LegacyDataUnclaimed)
                entries = [.. entries.Select(s => s.Id == server.Id ? s with { LegacyDataUnclaimed = false } : s)];
        }
        Commit(_state with
        {
            Entries = [.. entries.Select(s => s.Id == server.Id ? s with { LastUsedAtEpochMs = now } : s)],
            Accounts = [.. _state.Accounts.Where(a => a.Id != account.Id), account],
            ActiveAccountId = account.Id,
        });
        return account;
    }

    public void MarkNeedsSignIn(string accountId) =>
        Commit(_state with { Accounts = [.. _state.Accounts.Select(a => a.Id == accountId ? a with { NeedsSignIn = true, AccessTokenExpiresAt = null } : a)] });

    public IReadOnlyList<SavedAccount> RemoveAccount(string accountId, bool removeServer = false)
    {
        var account = _state.Accounts.FirstOrDefault(a => a.Id == accountId) ?? throw new ArgumentException("Saved account was not found.");
        if (removeServer) return Remove(account.ServerId);
        Commit(_state with
        {
            Accounts = [.. _state.Accounts.Where(a => a.Id != accountId)],
            ActiveAccountId = _state.ActiveAccountId == accountId ? null : _state.ActiveAccountId,
        });
        return [account];
    }

    public IReadOnlyList<SavedAccount> Remove(string id)
    {
        var removed = _state.Accounts.Where(a => a.ServerId == id).ToArray();
        var state = _state with
        {
            Entries = [.. _state.Entries.Where(s => s.Id != id)],
            Accounts = [.. _state.Accounts.Where(a => a.ServerId != id)],
        };
        if (_state.ActiveServerId == id)
        {
            var next = state.Entries.OrderByDescending(s => s.LastUsedAtEpochMs).FirstOrDefault()?.Id;
            state = state with { ActiveServerId = next, ActiveAccountId = next is null ? null : CurrentAccountOf(state, next)?.Id };
        }
        Commit(state);
        return removed;
    }

    public int RemoveAccountlessServers()
    {
        var keep = _state.Entries.Where(s => s.Id == _state.ActiveServerId || _state.Accounts.Any(a => a.ServerId == s.Id)).ToArray();
        var removed = _state.Entries.Length - keep.Length;
        if (removed > 0) Commit(_state with { Entries = keep });
        return removed;
    }

    public AccountRoute Route(bool selectionRequired, Func<SavedAccount, bool> hasSession)
    {
        if (_state.Entries.Length == 0 || _state.ActiveServerId is null) return AccountRoute.ServerEntry;
        var open = _state.Accounts.FirstOrDefault(a => a.Id == _state.ActiveAccountId);
        if (open is not null && !open.NeedsSignIn && hasSession(open))
            return selectionRequired && _state.Accounts.Length >= 2 ? AccountRoute.ChangeAccount : AccountRoute.Restore;
        return _state.Accounts.Any(a => a.Id != open?.Id && !a.NeedsSignIn && hasSession(a)) ? AccountRoute.ChangeAccount : AccountRoute.SignIn;
    }

    private static bool? SameUser(SavedAccount account, string? serverUserId, string? username)
    {
        if (!string.IsNullOrEmpty(account.ServerUserId) && !string.IsNullOrEmpty(serverUserId))
            return string.Equals(account.ServerUserId, serverUserId, StringComparison.Ordinal);
        if (!string.IsNullOrWhiteSpace(account.Username) && !string.IsNullOrWhiteSpace(username))
            return string.Equals(account.Username, username, StringComparison.OrdinalIgnoreCase);
        return null;
    }

    private static SavedAccount? CurrentAccountOf(SavedServerState state, string serverId) =>
        state.Accounts.Where(a => a.ServerId == serverId).OrderBy(a => a.NeedsSignIn).ThenByDescending(a => a.LastUsedAtEpochMs).FirstOrDefault();

    private static SavedServer[] Order(SavedServerState state) =>
        [.. state.Entries.OrderByDescending(s => s.Id == state.ActiveServerId).ThenByDescending(s => s.LastUsedAtEpochMs)];

    private long Now() => _time.GetUtcNow().ToUnixTimeMilliseconds();
    private void Commit(SavedServerState state)
    {
        _storage.Write(JsonSerializer.Serialize(state));
        _state = state;
    }
}
