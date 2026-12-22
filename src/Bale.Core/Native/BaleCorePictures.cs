using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>
/// The pictures' downloads and their folder on disk (native/bale-core/src/pictures.rs): one download per picture however
/// many ask for it, at most 16 per server, dropped connections retried, oldest files deleted above 512 MB.
/// </summary>
public static unsafe class BaleCorePictures
{
    /// <summary>Longer paths fail; the app's cache folder plus a 40-character file name is far below it.</summary>
    private const int PathCapacity = 1024;

    /// <summary>Once per process, before anything else. False when the folder can't be used.</summary>
    public static bool Open(string folder)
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
    {
        var urlBytes = Encoding.UTF8.GetBytes(NativeAddress.Of(uri));
        var identityBytes = Encoding.UTF8.GetBytes(identity);
        var completion = new TaskCompletionSource<string?>(TaskCreationOptions.RunContinuationsAsynchronously);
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
        return Task.FromResult(cached ? Encoding.UTF8.GetString(path, (int)length) : null);
    }

    /// <summary>Deletes the oldest files when the folder has grown too large, on a thread of its own.</summary>
    public static void Trim() => bale_core_pictures_trim();

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static void Completed(nint context, byte* path, nuint length)
    {
        var handle = GCHandle.FromIntPtr(context);
        var completion = (TaskCompletionSource<string?>)handle.Target!;
        handle.Free();
        completion.TrySetResult(path is null ? null : Encoding.UTF8.GetString(path, (int)length));
    }

    private const string Library = "bale_core";

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_pictures_open(byte* folder, nuint length);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_pictures_get(byte* url, nuint urlLength, byte* identity, nuint identityLength,
        delegate* unmanaged[Cdecl]<nint, byte*, nuint, void> completed, nint context, byte* path, nuint pathCapacity, nuint* pathLength);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_pictures_trim();
}
