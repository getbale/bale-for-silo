using Bale.Core.Connection;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>Each saved account's tokens in its own PasswordVault slot (its CredentialKey), for background reads.</summary>
internal sealed class VaultAccountCredentials : IAccountCredentials
{
    public static VaultAccountCredentials Instance { get; } = new();

    private VaultAccountCredentials()
    {
    }

    public string? LoadRefreshToken(SavedAccount account) => StoredSignIns.RefreshToken(account);

    public string? LoadAccessToken(SavedAccount account) => StoredSignIns.AccessToken(account);

    public void SaveTokens(SavedAccount account, string refreshToken, string? accessToken)
    {
        StoredSignIns.KeepRefreshToken(account, refreshToken);
        StoredSignIns.KeepAccessToken(account, accessToken);
    }
}
