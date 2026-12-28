// FFmpegInteropX's own names for what the debug server says of a film's decoder (DebugVideoMediaType). Windows CI compiles
// against the pinned WinRT package and builds the actual MSIX.
namespace FFmpegInteropX
{
    internal enum VideoDecoderMode { Automatic, AutomaticSystemDecoder, ForceSystemDecoder, ForceFFmpegSoftwareDecoder }
    internal enum DecoderEngine { SystemDecoder, FFmpegSoftwareDecoder, FFmpegD3D11HardwareDecoder }
    internal enum HardwareDecoderStatus { Unknown, Available, NotAvailable }
}
