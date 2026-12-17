#if DEBUG_SERVER
using System.Text.Json;
using Windows.ApplicationModel;

namespace Bale.Xbox.Services;

/// <summary>Passes a cached artwork file to an existing Rust host without replacing its loading fallback.</summary>
internal sealed class RustAvatarPicture
{
    private Uri? _uri;
    private string? _path;
    private int _version;

    internal string? PathOnDisk => _path;

    internal async void Show(Uri? uri, Action refresh)
    {
        if (uri == _uri) return;
        _uri = uri;
        _path = null;
        var version = ++_version;
        if (uri is null) return;
        try
        {
            var path = uri.Scheme == "ms-appx"
                ? Path.Combine(Package.Current.InstalledLocation.Path, Uri.UnescapeDataString(uri.AbsolutePath.TrimStart('/')))
                : await Artwork.CachedFileAsync(uri);
            if (version != _version || path is null) return;
            _path = path;
            refresh();
        }
        catch (Exception ex) { Log.Error("Rust avatar picture", ex); }
    }

    internal void Write(Utf8JsonWriter json, uint tint, string initial, string? fill = null)
    {
        json.WriteStartObject("avatar");
        json.WriteNumber("tint", tint);
        json.WriteString("initial", initial);
        if (fill is not null) json.WriteString("fill", fill);
        if (_path is not null) json.WriteString("path", _path);
        json.WriteEndObject();
    }
}
#endif
