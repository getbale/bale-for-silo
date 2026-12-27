using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>
/// The login that Rust holds, for the tests alone: only a library built for them gives it away (abi_api/login.rs), and nothing in the
/// app asks for it.
/// </summary>
internal static class LoginTokens
{
    extension(SiloClient client)
    {
        public string? AccessToken => client.Calls.Tokens?.AccessToken;

        public string? RefreshToken => client.Calls.Tokens?.RefreshToken;

        /// <summary>That the PIN of the profile was given.</summary>
        public string? ProfileToken => client.Calls.Tokens?.Proof;
    }

    extension(BaleCoreApi calls)
    {
        /// <summary>Null when nobody is signed in.</summary>
        public KeptLogin? Tokens => calls.ChangeLogin("tokens", null, KeptLoginJson.Default.KeptLogin);
    }
}

internal sealed record KeptLogin(string RefreshToken, string? AccessToken, string? Proof, string? KeptAs);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(KeptLogin))]
internal sealed partial class KeptLoginJson : JsonSerializerContext;
