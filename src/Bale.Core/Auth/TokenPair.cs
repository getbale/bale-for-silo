using System.Text.Json.Serialization;

namespace Bale.Core.Auth;

/// <summary>
/// A login as the server hands it out (native/bale-core/src/account_calls/session.rs). A class and not a record, because a
/// record's text shows its members.
/// </summary>
public sealed class TokenPair
{
    public string? AccessToken { get; set; }
    public string? RefreshToken { get; set; }
    /// <summary>Seconds until the access token ends.</summary>
    public long? ExpiresIn { get; set; }
    /// <summary>Null when the login was only renewed.</summary>
    public Account? User { get; set; }
}

/// <summary>The account somebody is signed in with.</summary>
public sealed class Account
{
    public string? Id { get; set; }
    public string? Username { get; set; }
    public AccountRole? Role { get; set; }
}

[JsonConverter(typeof(JsonStringEnumConverter<AccountRole>))]
public enum AccountRole { Admin, User }
