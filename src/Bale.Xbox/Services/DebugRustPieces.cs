#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// It takes no keys and sends no events. One per thread; a newer one ends the older. UI thread only.
/// keys and sends no events. One per thread; a newer one ends the older. UI thread only.
/// </summary>
internal sealed unsafe partial class DebugRustPieces : IDisposable
{
    private const uint ExpectedAbi = 29;
    private const string Library = "bale_ui.dll";

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pieces_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pieces_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pieces_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pieces_close(ulong handle);

    private ulong _handle;
    private string? _sent;

    private DebugRustPieces(ulong handle) => _handle = handle;

    internal static DebugRustPieces? Current { get; private set; }

    internal static string? LastOpenFailure { get; private set; }

    internal bool IsOpen => _handle != 0;

    /// <summary>The host size (epx) and scale last given at open or resize, for `rust-shell stats`.</summary>
    internal (float Width, float Height, float Scale) Size { get; private set; }

    /// <summary>The row count and focused row of the last send, for `rust-shell stats`.</summary>
    internal string Rows { get; set; } = "none sent";

    /// <summary>Which menu the slot draws (library, for-you), for `rust-shell stats`.</summary>
    internal string Menu { get; set; } = "none";

    /// <summary>The pieces in the last send.</summary>
    internal int Pieces { get; set; }

    /// <summary>Opens an empty slot (drawn once <see cref="Set"/> says what it is); null (and logged) when it can't.</summary>
    internal static DebugRustPieces? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            if (!(width >= 1 && height >= 1)) return Failed($"pieces not opened: host size {width}x{height}");
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi) return Failed($"bale_ui ABI {abi}, expected {ExpectedAbi}");
            Current?.Dispose();
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            fixed (byte* path = assets)
                hr = bale_ui_pieces_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            if (hr < 0 || handle == 0) return Failed($"bale_ui_pieces_open failed 0x{unchecked((uint)hr):X8}");
            LastOpenFailure = null;
            Current = new DebugRustPieces(handle) { Size = (width, height, scale) };
            return Current;
        }
        catch (Exception ex)
        {
            Log.Error("Rust pieces open", ex);
            return Failed(ex.GetType().Name + ": " + ex.Message);
        }
        finally
        {
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
        }
    }

    private static DebugRustPieces? Failed(string why)
    {
        LastOpenFailure = why;
        Log.Info("Rust pieces: " + why);
        return null;
    }

    /// <summary>The pieces as they are now; sent only when it changed.</summary>
    internal void Set(string json)
    {
        if (json == _sent) return;
        _sent = json;
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes)
            Check("set", bale_ui_pieces_set(_handle, text, (nuint)bytes.Length));
    }

    internal void Resize(float width, float height, float scale)
    {
        if (!(width >= 1 && height >= 1)) return;
        Size = (width, height, scale);
        Check("resize", bale_ui_pieces_resize(_handle, width, height, scale));
    }

    private void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust pieces {what} failed 0x{unchecked((uint)hr):X8}");
    }

    public void Dispose()
    {
        if (_handle == 0) return;
        bale_ui_pieces_close(_handle);
        _handle = 0;
        if (ReferenceEquals(Current, this)) Current = null;
    }
}
#endif
