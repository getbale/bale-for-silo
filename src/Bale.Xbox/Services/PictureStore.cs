using Bale.Core.Native;
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The folder of every poster, still, logo, photo and backdrop. The native library downloads them and keeps them there
/// (<see cref="BaleCorePictures"/>); only the app knows where it is.
/// </summary>
internal static class PictureStore
{
    /// <summary>Once, before the first page. The folder is kept under its cap, oldest-used files first, off the UI thread.</summary>
    internal static void Open()
    {
        if (BaleCorePictures.Open(Path.Combine(ApplicationData.Current.LocalCacheFolder.Path, "art"))) BaleCorePictures.Trim();
        else Log.Info("Pictures: the cache folder can't be used");
    }
}
