using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>One saved server, as the list keeps it. Its accounts and their secrets are elsewhere.</summary>
/// <remarks>
/// <see cref="LegacyDataUnclaimed"/>: the server had no session when accounts were introduced, so the next account to sign in
/// here takes over the data from before (ServerEntry.kt legacyDataUnclaimed).
/// <see cref="UserOverrideName"/> keeps names saved by earlier versions. It wins over the name the server gives itself.
/// </remarks>
public sealed record SavedServer(
    string Id, string Url, string? FetchedName = null, long LastUsedAtEpochMs = 0, string? VerifiedServerId = null,
    bool LegacyDataUnclaimed = false, string? UserOverrideName = null)
{
    /// <summary>ServerEntry.kt displayName: the viewer's name, else the server's own, else the host.</summary>
    public string DisplayName => BaleCoreConnection.ServerDisplayName(Url, FetchedName, UserOverrideName);
}

/// <summary>
/// One saved login on one saved server (AccountEntry.kt). <see cref="Id"/> is made on this device and never changes;
/// <see cref="ServerUserId"/> only finds duplicates. Rust keeps the secrets in the vault, under <see cref="CredentialKey"/>.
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

/// <summary>
/// The saved servers and accounts, which Rust keeps (native/bale-core/src/app_session/saved_list.rs). The app's own list changes
/// with the session (<see cref="AppSession"/>); here is what the pages show of it, and the few changes that concern nobody who
/// is signed in.
/// </summary>
public sealed class SavedServerRegistry
{
    /// <summary>Numbers what is read, so that it can be stopped.</summary>
    private static long _lastRead;

    /// <summary>The app's own is 0; made-up ones have other numbers.</summary>
    private readonly ulong _list;
    private readonly Lock _gate = new();
    private ulong _version;
    private SavedServerState _state = new([], [], null, null, []);

    private SavedServerRegistry(ulong list) => _list = list;

    /// <summary>The app's own. It can be read once <see cref="AppSession.OpenPage"/> has read it.</summary>
    internal static SavedServerRegistry OfApp { get; } = new(0);

#if DEBUG_SERVER
    /// <summary>Two servers with three accounts, which only this program knows.</summary>
    public static SavedServerRegistry MakeUp() => new(BaleCoreConnection.MakeUpList());
#endif

    /// <summary>
    /// Something in it is another now. On the thread that changed it, and while nobody else can change it: a handler only passes
    /// that on.
    /// </summary>
    public event Action? Changed;

    internal void TellChanged() => Changed?.Invoke();

    /// <summary>The list as it is now. Rust gives it again only when it has changed.</summary>
    public SavedServerState Snapshot
    {
        get
        {
            lock (_gate)
            {
                if (BaleCoreConnection.KnownList(_list, _version) is { } known) (_version, _state) = known;
                return _state;
            }
        }
    }

    /// <summary>The active server.</summary>
    public SavedServer? Active
    {
        get
        {
            var now = Snapshot;
            return now.Entries.FirstOrDefault(server => server.Id == now.ActiveServerId);
        }
    }

    /// <summary>The open account on the active server; null while signing in there.</summary>
    public SavedAccount? ActiveAccount
    {
        get
        {
            var now = Snapshot;
            return now.Accounts.FirstOrDefault(account => account.Id == now.ActiveAccountId);
        }
    }

    /// <summary>A server's accounts in the order they were added.</summary>
    public IReadOnlyList<SavedAccount> AccountsOn(string serverId) => BaleCoreConnection.AccountsOn(Snapshot, serverId);

    public SavedServer? Find(Uri server)
    {
        var id = BaleCoreConnection.IdFor(server.ToString());
        return Snapshot.Entries.FirstOrDefault(saved => saved.Id == id);
    }

    /// <summary>Nothing may be sent to this address before the viewer agreed to do without encryption.</summary>
    public bool RequiresHttpApproval(Uri server) => BaleCoreConnection.RequiresHttpApproval(_list, ServerAddress.ToBaseUrl(server));

    /// <summary>The viewer agreed to use this server without encryption.</summary>
    public void ApproveHttp(Uri server) => Change("approve_http", json => json.WriteString("server", ServerAddress.ToBaseUrl(server)));

    /// <summary>What the server calls itself, when it is the active one.</summary>
    public void LearnName(string server, string name) => Change("learn_name", json =>
    {
        json.WriteString("server", server);
        json.WriteString("name", name);
    });

    /// <summary>Forgets a server that nobody is signed in to. <see cref="AppSession.RemoveServer"/> also ends its sessions.</summary>
    public void Remove(string id) => Change("remove_server", json => json.WriteString("id", id));

    /// <summary>
    /// Reads how many profiles each account has, with the account's own login, and waits for every server: not for the UI thread.
    /// A server that can't be reached or refuses the login keeps the last number.
    /// </summary>
    /// <returns>How many numbers are others now.</returns>
    public int ReadProfileCounts(CancellationToken cancellationToken)
    {
        var ticket = Interlocked.Increment(ref _lastRead);
        int changed;
        using (cancellationToken.Register(() => BaleCoreConnection.StopProfileCounts(ticket)))
            changed = BaleCoreConnection.ReadProfileCounts(_list, ticket);
        if (_list != 0 && changed > 0) TellChanged();
        return changed;
    }

    // ---- Only for a made-up list (debug server): the app's own changes with its session.

    public void AddAndActivate(Uri server, string? name = null, string? verifiedServerId = null) => Change("add_server", json =>
    {
        json.WriteString("server", server.ToString());
        json.WriteString("name", name);
        json.WriteString("verified_id", verifiedServerId);
    });

    /// <summary>Makes the account the open one on its server, or with null none of them.</summary>
    public void ActivateAccount(string serverId, string? accountId) => Change("open_account", json =>
    {
        json.WriteString("server_id", serverId);
        json.WriteString("account_id", accountId);
    });

    public void RemoveAccount(string accountId, bool removeServer = false) => Change("remove_account", json =>
    {
        json.WriteString("id", accountId);
        json.WriteBoolean("removes_server", removeServer);
    });

    private void Change(string change, Action<Utf8JsonWriter> write)
    {
        BaleCoreConnection.ChangeList(_list, change, write);
        // Rust tells of the app's own.
        if (_list != 0) TellChanged();
    }
}
