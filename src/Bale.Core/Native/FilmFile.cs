#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>The bytes that a film's reader has, for the debug server's look into a file before the film opens.</summary>
internal sealed unsafe class FilmFile(ulong film) : Stream
{
    private readonly long _length = (long)bale_film_file_length(film);

    public override bool CanRead => true;
    public override bool CanSeek => true;
    public override bool CanWrite => false;
    public override long Length => _length;
    public override long Position { get; set; }

    public override int Read(Span<byte> buffer)
    {
        if (buffer.IsEmpty) return 0;
        int read;
        fixed (byte* bytes = buffer) read = bale_film_read_bytes(film, (ulong)Position, bytes, (uint)buffer.Length);
        if (read < 0) Marshal.ThrowExceptionForHR(read);
        Position += read;
        return read;
    }

    public override int Read(byte[] buffer, int offset, int count) => Read(buffer.AsSpan(offset, count));

    public override long Seek(long offset, SeekOrigin origin) => Position = origin switch
    {
        SeekOrigin.Begin => offset,
        SeekOrigin.Current => Position + offset,
        _ => _length + offset,
    };

    public override void Flush() { }
    public override void SetLength(long value) => throw new NotSupportedException();
    public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();

    [DllImport("bale_native", ExactSpelling = true)] private static extern ulong bale_film_file_length(ulong film);
    [DllImport("bale_native", ExactSpelling = true)] private static extern int bale_film_read_bytes(ulong film, ulong position, byte* buffer, uint capacity);
}
#endif
