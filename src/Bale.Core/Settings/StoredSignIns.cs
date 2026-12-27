using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Settings;

/// <summary>
/// The secrets of the saved accounts, which Rust keeps in the credential vault (native/bale-core/src/app_storage), each
/// account's under its <see cref="SavedAccount.CredentialKey"/>; a migrated account keeps the old per-server one.
/// </summary>
public static class StoredSignIns
{
    /// <summary>Whether it can be opened without signing in again. The secret itself isn't read.</summary>
    public static bool HasSession(SavedAccount account) => HasSession(account.CredentialKey);

    internal static bool HasSession(string key) =>
        BaleCoreNative.Call("storage.has_session", key, BaleCoreJson.Default.String, BaleCoreJson.Default.Boolean);

    public static string? RefreshToken(SavedAccount account) => Read("refresh_token", account);

    public static string? AccessToken(SavedAccount account) => Read("access_token", account);

    public static string? ProfileProof(SavedAccount account) => Read("profile_proof", account);

    public static void KeepRefreshToken(SavedAccount account, string token) => Keep("refresh_token", account, token);

    /// <summary>None, or an empty one, leaves none stored; so for the proof.</summary>
    public static void KeepAccessToken(SavedAccount account, string? token) => Keep("access_token", account, token);

    public static void KeepProfileProof(SavedAccount account, string? proof) => Keep("profile_proof", account, proof);

    /// <summary>All of the account's secrets, and the list of the films' servers with them.</summary>
    public static void Forget(SavedAccount account) =>
        BaleCoreNative.Call("storage.forget_secrets", account.CredentialKey, BaleCoreJson.Default.String, BaleCoreJson.Default.JsonElement);

    private static string? Read(string secret, SavedAccount account) =>
        BaleCoreNative.Call("storage.read_secret", json => Write(json, secret, account), BaleCoreJson.Default.String);

    private static void Keep(string secret, SavedAccount account, string? value) =>
        BaleCoreNative.Call("storage.keep_secret", json =>
        {
            Write(json, secret, account);
            json.WriteString("value", value);
        }, BaleCoreJson.Default.JsonElement);

    private static void Write(Utf8JsonWriter json, string secret, SavedAccount account)
    {
        json.WriteString("secret", secret);
        json.WriteString("key", account.CredentialKey);
    }
}
