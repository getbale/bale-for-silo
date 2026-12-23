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

    /// <summary>For the sign-in, which still uses the generated client.</summary>
    internal static TokenPair? From(Api.Models.TokenPair? tokens) => tokens is null ? null : new()
    {
        AccessToken = tokens.AccessToken,
        RefreshToken = tokens.RefreshToken,
        ExpiresIn = tokens.ExpiresIn,
        User = tokens.User is not { } user ? null : new()
        {
            Id = user.Id,
            Username = user.Username,
            Role = user.Role switch
            {
                Api.Models.Account_role.Admin => AccountRole.Admin,
                Api.Models.Account_role.User => AccountRole.User,
                _ => null,
            },
        },
    };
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
