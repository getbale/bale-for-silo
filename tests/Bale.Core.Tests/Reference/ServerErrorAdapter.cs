using System.Diagnostics.CodeAnalysis;
using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Abstractions.Serialization;
using Microsoft.Kiota.Abstractions.Store;
using GeneratedProblem = Bale.Core.Api.Models.Problem;
using KiotaApiException = Microsoft.Kiota.Abstractions.ApiException;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The generated client's way to the server, with its two error classes turned into Bale's (<see cref="ApiException"/>,
/// <see cref="Problem"/>): the same values and the same message.
/// </summary>
internal sealed class ServerErrorAdapter(IRequestAdapter kiota) : IRequestAdapter
{
    // The adapter reads a value's type from its public fields when the app is compiled ahead of time.
    private const DynamicallyAccessedMemberTypes Fields = DynamicallyAccessedMemberTypes.PublicFields;

    public string? BaseUrl
    {
        get => kiota.BaseUrl;
        set => kiota.BaseUrl = value;
    }

    public ISerializationWriterFactory SerializationWriterFactory => kiota.SerializationWriterFactory;

    public void EnableBackingStore(IBackingStoreFactory backingStoreFactory) => kiota.EnableBackingStore(backingStoreFactory);

    public Task<T?> SendAsync<T>(RequestInformation requestInfo, ParsableFactory<T> factory,
        Dictionary<string, ParsableFactory<IParsable>>? errorMapping = null, CancellationToken cancellationToken = default) where T : IParsable =>
        Translated(kiota.SendAsync(requestInfo, factory, errorMapping, cancellationToken));

    public Task<IEnumerable<T>?> SendCollectionAsync<T>(RequestInformation requestInfo, ParsableFactory<T> factory,
        Dictionary<string, ParsableFactory<IParsable>>? errorMapping = null, CancellationToken cancellationToken = default) where T : IParsable =>
        Translated(kiota.SendCollectionAsync(requestInfo, factory, errorMapping, cancellationToken));

    public Task<T?> SendPrimitiveAsync<[DynamicallyAccessedMembers(Fields)] T>(RequestInformation requestInfo,
        Dictionary<string, ParsableFactory<IParsable>>? errorMapping = null, CancellationToken cancellationToken = default) =>
        Translated(kiota.SendPrimitiveAsync<T>(requestInfo, errorMapping, cancellationToken));

    public Task<IEnumerable<T>?> SendPrimitiveCollectionAsync<[DynamicallyAccessedMembers(Fields)] T>(RequestInformation requestInfo,
        Dictionary<string, ParsableFactory<IParsable>>? errorMapping = null, CancellationToken cancellationToken = default) =>
        Translated(kiota.SendPrimitiveCollectionAsync<T>(requestInfo, errorMapping, cancellationToken));

    public Task SendNoContentAsync(RequestInformation requestInfo, Dictionary<string, ParsableFactory<IParsable>>? errorMapping = null,
        CancellationToken cancellationToken = default) =>
        Translated(Nothing(kiota.SendNoContentAsync(requestInfo, errorMapping, cancellationToken)));

    public Task<T?> ConvertToNativeRequestAsync<T>(RequestInformation requestInfo, CancellationToken cancellationToken = default) =>
        kiota.ConvertToNativeRequestAsync<T>(requestInfo, cancellationToken);

    private static async Task<bool> Nothing(Task request)
    {
        await request.ConfigureAwait(false);
        return true;
    }

    private static async Task<T> Translated<T>(Task<T> request)
    {
        try
        {
            return await request.ConfigureAwait(false);
        }
        catch (Exception error) when (error is KiotaApiException or AggregateException)
        {
            throw Of(error);
        }
    }

    /// <summary>Bale's class for one of the generated client; also inside its "too many retries". Any other error stays itself.</summary>
    internal static Exception Of(Exception error) => error switch
    {
        GeneratedProblem problem => new Problem
        {
            ResponseStatusCode = problem.ResponseStatusCode, Status = problem.Status,
            Type = problem.Type, Title = problem.Title, Detail = problem.Detail,
            // It reads a reason it doesn't know as none.
            Reason = problem.Reason switch
            {
                Api.Models.Problem_reason.Admin => "admin",
                Api.Models.Problem_reason.No_progress => "no_progress",
                _ => null,
            },
            Errors = problem.Errors?.Select(field => new ProblemError(field.Location, field.Code)).ToList(),
        },
        KiotaApiException refused => new ApiException(refused.Message) { ResponseStatusCode = refused.ResponseStatusCode },
        AggregateException several => new AggregateException(several.InnerExceptions.Select(Of)),
        _ => error,
    };
}
