using System.Security.Cryptography;
using System.Text;
using Bale.Core;
using Windows.Foundation.Collections;
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// Where a library's Browse keeps its Sort and Filter, for one server, profile, library and media type
/// (BrowsePrefsStore.kt: kept unless the viewer turned it off). The choices are the page's own JSON
/// (native/bale-app/src/grid_page/filter.rs).
/// </summary>
internal sealed class LibraryBrowseSettings(SiloClient client, string libraryId, string? mediaType)
{
    private readonly string _key = "LibraryBrowse." + Convert.ToHexString(SHA256.HashData(
        Encoding.UTF8.GetBytes($"{client.Server}\n{AppSettings.ProfileScope(client.ProfileId)}\n{libraryId}\n{mediaType}")));

    private static IPropertySet Values => ApplicationData.Current.LocalSettings.Values;

    public bool Preserve => Values[_key + ".preserve"] is not false;

    /// <summary>The kept choices; null when there are none.</summary>
    public string? Filter => Preserve ? Values[_key] as string : null;

    public void Save(string filter)
    {
        try
        {
            Values[_key] = filter;
        }
        catch (Exception ex)
        {
            // A full settings store must not prevent browsing or close the input handler natively.
            Log.Error("Save library browse preferences", ex);
        }
    }

    public void SetPreserve(bool preserve, string filter)
    {
        Values[_key + ".preserve"] = preserve;
        if (preserve) Save(filter);
        else Values.Remove(_key);
    }
}
