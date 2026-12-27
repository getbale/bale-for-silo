using System.Globalization;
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

    /// <summary>Makes a Search page, with nothing in its field.</summary>
    public AppPage CreateSearchPage() => _native.CreatePage(AppPage.SearchStart());
    /// <summary>Makes the Calendar.</summary>
    /// <param name="filter">The view that was kept: following, trending or all.</param>
    /// <param name="language">The viewer's.</param>
    public AppPage CreateCalendarPage(string? filter, CultureInfo language) => _native.CreatePage(AppPage.CalendarStart(filter, language));
}
