using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>ServerEntry.kt: URL identity, branding and recency. Accounts and secrets live elsewhere.</summary>
/// <remarks>
/// <see cref="LegacyDataUnclaimed"/>: the server had no session when accounts were introduced, so the next
/// account to sign in here adopts its pre-account local data (ServerEntry.kt legacyDataUnclaimed).
/// <see cref="UserOverrideName"/> is what the viewer typed in Rename Server (ServerEntry.kt userOverrideName); it wins
/// over the name the server gives itself. Lists saved before renaming existed read it as null.
/// </remarks>
public sealed record SavedServer(
    string Id, string Url, string? FetchedName = null, long LastUsedAtEpochMs = 0, string? VerifiedServerId = null,
    bool LegacyDataUnclaimed = false, string? UserOverrideName = null)
{
    /// <summary>ServerEntry.kt displayName: the viewer's name, else the server's own, else the host.</summary>
    public string DisplayName => BaleCoreConnection.ServerDisplayName(Url, FetchedName, UserOverrideName);

    /// <summary>TvAccountsScreen.kt serverHost: the address without its scheme, as Rename Server's value shows it.</summary>
    public string HostLabel => BaleCoreConnection.HostLabel(Url);
}

/// <summary>
/// AccountEntry.kt / silo-apple SavedSignIn: one saved login on one saved server. <see cref="Id"/> is a UUID made on
/// this device and never changes; <see cref="ServerUserId"/> only finds duplicates. Tokens stay in the platform vault
/// under <see cref="CredentialKey"/>.
/// </summary>
public sealed record SavedAccount(
    string Id, string ServerId, string CredentialKey, string? ServerUserId = null, string? Username = null,
    string? ProfileId = null, string? ProfileName = null, string? ProfileAvatar = null,
    DateTimeOffset? AccessTokenExpiresAt = null, int? ProfileCount = null, long AddedAtEpochMs = 0,
    long LastUsedAtEpochMs = 0, bool NeedsSignIn = false, bool AdoptsLegacyData = false)
{
    /// <summary>Management screens say "Account", never "User" (multi-account spec §2).</summary>
    public string DisplayName => BaleCoreConnection.AccountDisplayName(Username);

    /// <summary>
    /// The key scope for this account's device-local data on its server. The account migrated from the
    /// one-account-per-server layout keeps the old keys, so nothing has to move (spec §5.2 step 2).
    /// </summary>
    public string ServerScope => AdoptsLegacyData ? ServerId : $"{ServerId}.{Id}";

    /// <summary>Profile ids repeat across accounts (spec §5.1), so profile-keyed data also carries the account.</summary>
    public string ProfileScope(string profileId) => AdoptsLegacyData ? profileId : $"{Id}/{profileId}";
}

public sealed record SavedServerState(
    SavedServer[] Entries, SavedAccount[] Accounts, string? ActiveServerId, string? ActiveAccountId, string[] ApprovedHttpOrigins);

/// <summary>The pre-v1 LocalSettings snapshot. Migration never reads, removes or re-keys credential-vault secrets.</summary>
public sealed record LegacyServerSession(string? ServerUrl, string? FetchedName = null, string? ProfileId = null,
    string? ProfileName = null, string? ProfileAvatar = null, string? AccountName = null, DateTimeOffset? AccessTokenExpiresAt = null);

/// <summary>
/// What a first launch of the account layout migrates from: the one-account-per-server list (<paramref name="V1Json"/>),
/// else the older LocalSettings session. <paramref name="HasCredentials"/> says whether a vault slot holds a session;
/// it must not need the network.
/// </summary>
public sealed record SavedServerMigration(string? V1Json, LegacyServerSession? Legacy, Func<string, bool> HasCredentials);

public interface ISavedServerStorage
{
    string? Read();
    void Write(string json);
}

/// <summary>Where the app goes at launch or after an account change (TvAppNavigation.kt start destination).</summary>
public enum AccountRoute
{
    /// <summary>No saved server: server setup.</summary>
    ServerEntry,
    /// <summary>Restore the active account's saved session.</summary>
    Restore,
    /// <summary>Sign in on the active server (no account open, or the open one must sign in again).</summary>
    SignIn,
    /// <summary>Change Account as the root screen.</summary>
    ChangeAccount,
}

/// <summary>One saved server and its accounts in the order Change Account shows them (AccountGroups.kt).</summary>
public sealed record AccountServerGroup(SavedServer Server, IReadOnlyList<SavedAccount> Accounts);

/// <summary>
/// AndroidServerRegistry.kt with the multi-account layer (silo-apple multi-account spec §5): one durable blob holding
/// the servers, their accounts and the selection. Publish state only after a successful write.
/// </summary>
public sealed class SavedServerRegistry
{
    private readonly ISavedServerStorage _storage;
    private readonly TimeProvider _time;
    private readonly object _gate = new();
    private SavedServerState _state;

    public SavedServerRegistry(ISavedServerStorage storage, SavedServerMigration? migration = null, TimeProvider? time = null)
    {
        _storage = storage;
        _time = time ?? TimeProvider.System;
        if (storage.Read() is { } json)
        {
            // An unreadable blob is NOT an empty install: never remigrate or overwrite it.
            _state = BaleCoreConnection.Validate(JsonSerializer.Deserialize(json, SavedServerJson.Default.SavedServerState));
            return;
        }

        _state = migration is null ? Empty : Migrate(migration);
        // The written blob is also the migration marker: removing the last server must not resurrect old state.
        storage.Write(Serialize(_state));
    }

    private static SavedServerState Empty => new([], [], null, null, []);

    public SavedServerState Snapshot
    {
        get
        {
            lock (_gate) return _state with { Entries = [.. _state.Entries], Accounts = [.. _state.Accounts], ApprovedHttpOrigins = [.. _state.ApprovedHttpOrigins] };
        }
    }

    /// <summary>The active server.</summary>
    public SavedServer? Active { get { lock (_gate) return _state.Entries.FirstOrDefault(s => s.Id == _state.ActiveServerId); } }

    /// <summary>The open account on the active server; null while signing in there.</summary>
    public SavedAccount? ActiveAccount { get { lock (_gate) return _state.Accounts.FirstOrDefault(a => a.Id == _state.ActiveAccountId); } }

    /// <summary>Active server first, then by last use (TvServerListViewModel.kt / AccountGroups.kt).</summary>
    public IReadOnlyList<SavedServer> Sorted => BaleCoreConnection.Sorted(Snapshot);

    /// <summary>A server's accounts in the order they were added.</summary>
    public IReadOnlyList<SavedAccount> AccountsOn(string serverId)
    {
        lock (_gate) return BaleCoreConnection.AccountsOn(_state, serverId);
    }

    /// <summary>buildAccountGroups: the Change Account and Settings › Accounts order.</summary>
    public IReadOnlyList<AccountServerGroup> Groups => BaleCoreConnection.Groups(Snapshot);

    public static string IdFor(Uri server) => BaleCoreConnection.IdFor(server.ToString());

    public SavedServer? Find(Uri server)
    {
        var id = IdFor(server);
        lock (_gate) return _state.Entries.FirstOrDefault(s => s.Id == id);
    }

    /// <summary>
    /// Server setup's commit: upsert and activate the server. A server that is already saved reopens its most
    /// recently used account that still has a session; otherwise no account is open and sign-in follows.
    /// </summary>
    public void AddAndActivate(Uri server, string? name = null, string? verifiedServerId = null)
    {
        lock (_gate) Commit(BaleCoreConnection.AddAndActivate(_state, server.ToString(), name, verifiedServerId, Now()));
    }

    /// <summary>Makes a saved server active with its current account (its most recently used one).</summary>
    public void Activate(string id)
    {
        lock (_gate) Commit(BaleCoreConnection.Activate(_state, id, Now()));
    }

    /// <summary>
    /// TvChangeAccountViewModel.kt activate: makes <paramref name="accountId"/> on <paramref name="serverId"/> the open
    /// account. Null opens the server with no account, where a new sign-in starts.
    /// </summary>
    public void ActivateAccount(string serverId, string? accountId)
    {
        lock (_gate) Commit(BaleCoreConnection.ActivateAccount(_state, serverId, accountId, Now()));
    }

    public void UpdateActive(Func<SavedServer, SavedServer> update)
    {
        lock (_gate)
        {
            if (_state.Entries.FirstOrDefault(s => s.Id == _state.ActiveServerId) is { } current)
            {
                Commit(BaleCoreConnection.UpdateActive(_state, update(current)));
            }
            else
            {
                Commit(_state);
            }
        }
    }

    /// <summary>
    /// Rename Server (AndroidServerRegistry.kt rename): only the viewer's name changes. A blank name goes back to the
    /// name the server gives itself. False when the server is no longer saved.
    /// </summary>
    public bool Rename(string serverId, string? name)
    {
        lock (_gate)
        {
            if (BaleCoreConnection.Rename(_state, serverId, name) is not { } next) return false;
            Commit(next);
            return true;
        }
    }

    /// <summary>Updates the open account; nothing happens while no account is open.</summary>
    public void UpdateActiveAccount(Func<SavedAccount, SavedAccount> update)
    {
        lock (_gate)
        {
            if (_state.ActiveAccountId is not { } id || _state.Accounts.FirstOrDefault(a => a.Id == id) is not { } current) return;
            if (BaleCoreConnection.UpdateAccount(_state, id, update(current)) is { } next) Commit(next);
        }
    }

    /// <summary>Updates one saved account, open or not. False when it is no longer saved.</summary>
    public bool UpdateAccount(string accountId, Func<SavedAccount, SavedAccount> update)
    {
        lock (_gate)
        {
            if (_state.Accounts.FirstOrDefault(a => a.Id == accountId) is not { } current) return false;
            if (BaleCoreConnection.UpdateAccount(_state, accountId, update(current)) is not { } next) return false;
            Commit(next);
            return true;
        }
    }

    /// <summary>
    /// An account's profile count as just read (AccountProfilesRefresher.kt setCachedProfiles), for Change Account and
    /// Settings › Accounts offline. True when it changed; nothing is written when it didn't or the account is gone.
    /// </summary>
    public bool RecordProfileCount(string accountId, int count)
    {
        lock (_gate)
        {
            if (BaleCoreConnection.RecordProfileCount(_state, accountId, count) is not { } next) return false;
            Commit(next);
            return true;
        }
    }

    /// <summary>
    /// A sign-in finished on the active server. An account that is already saved there (same server user id, else
    /// the same username) is refreshed instead of duplicated; the open account being signed in again is refreshed
    /// unless the sign-in is provably someone else. Otherwise a new account is saved. Returns the now-open account.
    /// </summary>
    public SavedAccount AdoptSignIn(string? serverUserId, string? username)
    {
        lock (_gate)
        {
            var (next, account) = BaleCoreConnection.AdoptSignIn(_state, serverUserId, username, Now(), Guid.NewGuid().ToString("N"));
            Commit(next);
            return account;
        }
    }

    /// <summary>The server refused this account's credentials. Not a sign-out: the account stays (AccountEntry.kt).</summary>
    public void MarkNeedsSignIn(string accountId)
    {
        lock (_gate) Commit(BaleCoreConnection.MarkNeedsSignIn(_state, accountId));
    }

    /// <summary>
    /// Sign Out of one account (TvSignOutDialog.kt): the account leaves this device and its server stays saved, unless
    /// <paramref name="removeServer"/> also forgets the server (offered only for its last account). The caller forgets
    /// the returned accounts' vault slots after this durable write.
    /// </summary>
    public IReadOnlyList<SavedAccount> RemoveAccount(string accountId, bool removeServer = false)
    {
        lock (_gate)
        {
            var (next, removed) = BaleCoreConnection.RemoveAccount(_state, accountId, removeServer);
            Commit(next);
            return removed;
        }
    }

    /// <summary>
    /// Remove Server forgets the server and every account on it. Removing the active server promotes the most recently
    /// used remaining server and its current account (AndroidServerRegistry.kt). Returns the removed accounts.
    /// </summary>
    public IReadOnlyList<SavedAccount> Remove(string id)
    {
        lock (_gate)
        {
            var (next, removed) = BaleCoreConnection.Remove(_state, id);
            Commit(next);
            return removed;
        }
    }

    /// <summary>
    /// Spec §4.4: servers with no account are removed at launch (servers saved before accounts whose session had been
    /// signed out), except the active one, which the app is signing in to.
    /// </summary>
    public int RemoveAccountlessServers()
    {
        lock (_gate)
        {
            var (next, removed) = BaleCoreConnection.RemoveAccountlessServers(_state);
            if (removed > 0) Commit(next);
            return removed;
        }
    }

    /// <summary>
    /// TvAppNavigation.kt start destination with spec §4.2: Automatic restores the last account and profile; when
    /// selection is required and two or more accounts are saved, Change Account shows instead of the picker. With no
    /// account open, Change Account is the root while another account still has a session; otherwise sign-in.
    /// </summary>
    public AccountRoute Route(bool selectionRequired, Func<SavedAccount, bool> hasSession)
    {
        var state = Snapshot;
        var sessionIds = state.Accounts.Where(a => !a.NeedsSignIn && hasSession(a)).Select(a => a.Id).ToArray();
        return BaleCoreConnection.Route(state, selectionRequired, sessionIds);
    }

    public bool RequiresHttpApproval(Uri server)
    {
        var digest = ServerSetupAddress.OriginDigest(server);
        lock (_gate) return BaleCoreConnection.RequiresHttpApproval(_state, digest);
    }

    public void ApproveHttp(Uri server)
    {
        var digest = ServerSetupAddress.OriginDigest(server) ?? throw new ArgumentException("Cleartext approval requires a valid HTTP origin.");
        lock (_gate) Commit(BaleCoreConnection.ApproveHttp(_state, digest));
    }

    private SavedServerState Migrate(SavedServerMigration migration)
    {
        V1StateDto? v1;
        if (migration.V1Json is { } json)
        {
            v1 = BaleCoreConnection.MigrateParseV1(json);
        }
        else if (migration.Legacy is { } legacy)
        {
            v1 = BaleCoreConnection.MigrateFromLegacy(legacy, Now());
        }
        else
        {
            return Empty;
        }

        if (v1 is null) return Empty;
        var signedIn = v1.Entries.Select(e => migration.HasCredentials(e.CredentialKey)).ToArray();
        var newIds = signedIn.Where(static s => s).Select(_ => Guid.NewGuid().ToString("N")).ToArray();
        return BaleCoreConnection.MigrateFinish(v1, signedIn, newIds);
    }

    private long Now() => _time.GetUtcNow().ToUnixTimeMilliseconds();
    private static string Serialize(SavedServerState state) => JsonSerializer.Serialize(state, SavedServerJson.Default.SavedServerState);
    private void Commit(SavedServerState state)
    {
        _storage.Write(Serialize(state));
        _state = state;
    }
}

/// <summary>A same-directory replace keeps a failed write from destroying the previous list.</summary>
public sealed class FileSavedServerStorage(string path) : ISavedServerStorage
{
    public string? Read() => File.Exists(path) ? File.ReadAllText(path) : null;
    public void Write(string json)
    {
        var temporary = path + ".tmp";
        File.WriteAllText(temporary, json);
        File.Move(temporary, path, overwrite: true);
    }
}

[JsonSerializable(typeof(SavedServerState))]
internal partial class SavedServerJson : JsonSerializerContext;
