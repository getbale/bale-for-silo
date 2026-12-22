using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>
/// The pictures' downloads and their folder on disk (native/bale-core/src/pictures.rs): one download per picture however
/// many ask for it, at most 16 per server, dropped connections retried, oldest files deleted above 512 MB.
/// </summary>
public static class BaleCorePictures
{
    /// <summary>Longer paths fail; the app's cache folder plus a 40-character file name is far below it.</summary>
    private const int PathCapacity = 1024;

    /// <summary>Once per process, before anything else. False when the folder can't be used.</summary>
    public static unsafe bool Open(string folder)
    {
        BaleCoreNative.EnsureLoaded();
        var bytes = Encoding.UTF8.GetBytes(folder);
        fixed (byte* pointer = bytes) return bale_core_pictures_open(pointer, (nuint)bytes.Length) == 0;
    }

    /// <summary>
    /// The picture's file, downloaded first if needed; null when it can't be had. <paramref name="cached"/>: it was there
    /// already and the task is complete.
    /// </summary>
    /// <param name="uri">Where to get it.</param>
    /// <param name="identity">Which picture it is, whatever signature its address carries (ArtworkIdentity.Of).</param>
    /// <param name="cached">True for a file that was there already.</param>
    public static Task<string?> FileAsync(Uri uri, string identity, out bool cached)
        => PathAsync(FileResultAsync(uri, identity, out cached));

    private static async Task<string?> PathAsync(Task<PictureResult> result) =>
        (await result.ConfigureAwait(false)).Path;

    public readonly record struct PictureResult(string? Path, int HttpStatus)
    {
        public string FailureReason => HttpStatus == 0 ? "no answer" : $"HTTP {HttpStatus}";
    }

    /// <summary>Returns a path or the HTTP status when the server refused the picture.</summary>
    public static unsafe Task<PictureResult> FileResultAsync(Uri uri, string identity, out bool cached)
    {
        var urlBytes = Encoding.UTF8.GetBytes(NativeAddress.Of(uri));
        var identityBytes = Encoding.UTF8.GetBytes(identity);
        var completion = new TaskCompletionSource<PictureResult>(TaskCreationOptions.RunContinuationsAsynchronously);
        var context = GCHandle.Alloc(completion);
        var path = stackalloc byte[PathCapacity];
        nuint length = 0;
        int status;
        fixed (byte* urlPointer = urlBytes, identityPointer = identityBytes)
        {
            status = bale_core_pictures_get(urlPointer, (nuint)urlBytes.Length, identityPointer, (nuint)identityBytes.Length,
                &Completed, GCHandle.ToIntPtr(context), path, PathCapacity, &length);
        }
        cached = status == 1;
        if (status == 0) return completion.Task;
        // Completed won't run.
        context.Free();
        return Task.FromResult(cached
            ? new PictureResult(Encoding.UTF8.GetString(path, (int)length), 0)
            : new PictureResult(null, status is -404 or -410 ? -status : 0));
    }

    /// <summary>Deletes the oldest files when the folder has grown too large, on a thread of its own.</summary>
    public static void Trim() => bale_core_pictures_trim();

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static unsafe void Completed(nint context, byte* path, nuint length)
    {
        var handle = GCHandle.FromIntPtr(context);
        var completion = (TaskCompletionSource<PictureResult>)handle.Target!;
        handle.Free();
        // When the path is null, the native callback carries the HTTP error in the length slot.
        completion.TrySetResult(path is null
            ? new PictureResult(null, (int)length)
            : new PictureResult(Encoding.UTF8.GetString(path, (int)length), 0));
    }

#if DEBUG_SERVER
    // The native snapshot is bounded to 500 entries. A larger buffer is only needed if that format changes.
    public static unsafe byte[]? Stats()
    {
        var bytes = new byte[64 * 1024];
        fixed (byte* output = bytes)
        {
            var length = bale_core_pictures_stats(output, (nuint)bytes.Length);
            return length > 0 && length <= bytes.Length ? bytes[..length] : null;
        }
    }

    public static void Clear() => bale_core_pictures_clear();

    [DllImport(Library, ExactSpelling = true)]
    private static unsafe extern int bale_core_pictures_stats(byte* output, nuint capacity);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_pictures_clear();
#endif

    private const string Library = "bale_core";

    [DllImport(Library, ExactSpelling = true)]
    private static unsafe extern int bale_core_pictures_open(byte* folder, nuint length);

    [DllImport(Library, ExactSpelling = true)]
    private static unsafe extern int bale_core_pictures_get(byte* url, nuint urlLength, byte* identity, nuint identityLength,
        delegate* unmanaged[Cdecl]<nint, byte*, nuint, void> completed, nint context, byte* path, nuint pathCapacity, nuint* pathLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_pictures_trim();
}
