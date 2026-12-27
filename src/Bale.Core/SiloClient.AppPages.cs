using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core;

public sealed partial class SiloClient
{
    /// <summary>Makes a grid page, which reads as the acting profile and shows nothing before it is opened.</summary>
    /// <param name="filter">A library's kept choices, as the page gave them.</param>
    /// <param name="preserve">Whether the library keeps its choices.</param>
    public AppPage CreateGridPage(GridSource source, string? filter = null, bool preserve = false) =>
        _native.CreatePage(AppPage.GridStart(source, ProfileId, filter, preserve));

    /// <summary>Makes a person's page.</summary>
    public AppPage CreatePersonPage(string personId) => _native.CreatePage(AppPage.PersonStart(personId));

    /// <summary>Makes the Requests page.</summary>
    /// <param name="sample">With built-in rows, of which nothing is sent (debug server).</param>
    public AppPage CreateRequestsPage(bool sample = false) => _native.CreatePage(AppPage.RequestsStart(Requests.Viewer, sample));
}
