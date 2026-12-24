using Bale.Core.Connection;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

/// <summary>Whose request it is, as the generated client passes it on to <see cref="SiloRequestHandler"/>.</summary>
internal sealed class ActingProfileOption(ProfileRequestOption profile) : IRequestOption
{
    public ProfileRequestOption Profile { get; } = profile;

    /// <summary>For a request made without the generated client. Its library finds an option by the name of its type.</summary>
    public static void Set(HttpRequestMessage request, ProfileRequestOption profile) =>
        request.Options.Set(new HttpRequestOptionsKey<ActingProfileOption>(typeof(ActingProfileOption).FullName!), new(profile));
}
