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
/// The app's saved servers and accounts as they are now. Rust keeps and changes them (native/bale-core/src/app_session): here is
/// what the host reads of them, once the window's first page has made Rust read them.
/// </summary>
public sealed class SavedServerRegistry
{
    private readonly Lock _gate = new();
    private ulong _version;
    private SavedServerState _state = new([], [], null, null, []);

    private SavedServerRegistry() { }

    internal static SavedServerRegistry OfApp { get; } = new();

    /// <summary>The list as it is now. Rust gives it again only when it has changed.</summary>
    public SavedServerState Snapshot
    {
        get
        {
            lock (_gate)
            {
                if (BaleCoreConnection.KnownList(_version) is { } known) (_version, _state) = known;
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
}
