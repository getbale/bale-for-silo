using Bale.Core;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>
/// Where a library's Browse keeps its Sort and Filter, for one server, profile, library and media type
/// (BrowsePrefsStore.kt: kept unless the viewer turned it off). The choices are the page's own JSON
/// (native/bale-app/src/grid_page/filter.rs).
/// </summary>
internal sealed class LibraryBrowseSettings(SiloClient client, string libraryId, string? mediaType)
{
    private readonly StoredLibrary _library =
        new(client.Server.ToString(), AppSettings.ProfileScope(client.ProfileId), libraryId, mediaType);

    public bool Preserve => StoredSettings.IsLibraryFilterKept(_library);

    /// <summary>The kept choices; null when there are none.</summary>
    public string? Filter => StoredSettings.LibraryFilter(_library);

    public void Save(string filter)
    {
        try
        {
            StoredSettings.KeepLibraryFilter(_library, filter);
        }
        catch (Exception ex)
        {
            // A full settings store must not prevent browsing or close the input handler natively.
            Log.Error("Save library browse preferences", ex);
        }
    }

    public void SetPreserve(bool preserve, string filter)
    {
        StoredSettings.SetLibraryFilterKept(_library, preserve);
        if (preserve) Save(filter);
        else StoredSettings.KeepLibraryFilter(_library, null);
    }
}
