using Bale.Core.Api.Models;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Http.HttpClientLibrary.Middleware.Options;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests.Reference;

/// <summary>PasswordSignIn as it was on the generated client.</summary>
internal sealed class PasswordSignInReference : IDisposable
{
    private readonly SiloConnection _connection;

    public PasswordSignInReference(Uri server, ClientIdentity identity)
    {
        // A 307 must not forward a password to a different origin, even on a trusted LAN.
        _connection = new SiloConnection(server, identity, transport: new RustHttpHandler());
    }

    public async Task<SignInOptions> GetOptionsAsync(CancellationToken cancellationToken = default)
    {
        try
        {
            var providers = await _connection.Api.Api.V2.Auth.Providers.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            return new SignInOptions(providers?.PasswordLogin ?? true,
                providers?.Items?.FirstOrDefault(p => p.Mode == "oauth")?.DisplayName,
                providers?.Items?.FirstOrDefault(p => p.Mode == "credentials" && p.Id != "local")?.DisplayName);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException)
        {
            // TvLoginViewModel.kt retains the default password offer when discovery is temporarily unavailable.
            return new SignInOptions();
        }
    }

    public async Task<PasswordSignInResult> SubmitAsync(string username, string password, SignInOptions options, CancellationToken cancellationToken = default)
    {
        if (AuthInputRules.ValidationError(username, password) is { } error) return new(null, error);
        try
        {
            // openapi.json login: non_retryable. An uncertain sign-in must never create several sessions.
            var tokens = await _connection.Api.Api.V2.Auth.Login.PostAsync(new LoginInputBody { Username = username, Password = password },
                config => config.Options.Add(new RetryHandlerOption { MaxRetry = 0 }), cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            return string.IsNullOrWhiteSpace(tokens?.AccessToken) || string.IsNullOrWhiteSpace(tokens.RefreshToken)
                ? new(null, "Login failed") : new(SessionClientReference.Copy<TokenPair>(tokens), null);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        catch (ApiException ex)
        {
            var problem = ex as Problem;
            var code = problem?.Type?.Split('/').LastOrDefault();
            return new(null, AuthInputRules.FailureMessage(ex.ResponseStatusCode, code, options.ProviderName, options.DirectoryName, problem?.Detail), code == "local_login_disabled");
        }
        catch (Exception ex) when (ex is HttpRequestException or OperationCanceledException or IOException)
        {
            return new(null, "Network error. Check your connection.");
        }
    }

    public void Dispose() => _connection.Dispose();
}
