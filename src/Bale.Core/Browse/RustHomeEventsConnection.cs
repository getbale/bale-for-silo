using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading.Channels;
using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Browse;

internal sealed class RustHomeEventsConnection : IHomeEventsConnection
{
    private readonly SocketHandle _socket;
    private readonly SocketEvents _events;

    private RustHomeEventsConnection(SocketHandle socket, SocketEvents events, string? protocol)
    {
        _socket = socket;
        _events = events;
        SubProtocol = protocol;
    }

    public string? SubProtocol { get; }

    public int? CloseCode
    {
        get
        {
            var code = Volatile.Read(ref _events.Code);
            return code == 0 ? null : code;
        }
    }

    public static async Task<IHomeEventsConnection> ConnectAsync(
        Uri uri, IReadOnlyList<string> protocols, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        using var request = new MemoryStream();
        using (var json = new Utf8JsonWriter(request))
        {
            json.WriteStartObject();
            json.WriteString("url", NativeAddress.Of(uri));
            json.WriteStartArray("protocols");
            foreach (var protocol in protocols) json.WriteStringValue(protocol);
            json.WriteEndArray();
            json.WriteEndObject();
        }

        var events = new SocketEvents();
        var socket = Open(request.ToArray(), events);
        try
        {
            var protocol = await events.Opened.Task.WaitAsync(cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            return new RustHomeEventsConnection(socket, events, protocol);
        }
        catch
        {
            socket.Dispose();
            cancellationToken.ThrowIfCancellationRequested();
            throw;
        }
    }

    private static unsafe SocketHandle Open(byte[] request, SocketEvents events)
    {
        BaleCoreNative.EnsureLoaded();
        var context = GCHandle.Alloc(events);
        nint socket;
        int status;
        try
        {
            fixed (byte* pointer = request)
                status = bale_core_events_open(pointer, (nuint)request.Length, &OnEvent,
                    GCHandle.ToIntPtr(context), out socket);
        }
        catch
        {
            context.Free();
            throw;
        }
        if (status == 0) return new SocketHandle(socket);
        context.Free();
        throw new HomeEventsConnectException(null, new IOException("The events socket could not start."));
    }

    public async Task<string?> ReceiveAsync(CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var text = _events.Messages.Reader;
        while (await text.WaitToReadAsync(cancellationToken).ConfigureAwait(false))
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (text.TryRead(out var message)) return message;
        }
        cancellationToken.ThrowIfCancellationRequested();
        return null;
    }

    public unsafe Task SendAsync(string text, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var bytes = Encoding.UTF8.GetBytes(text);
        fixed (byte* pointer = bytes)
        {
            if (bale_core_events_send(_socket, pointer, (nuint)bytes.Length) != 0)
                throw new IOException("The events socket has ended.");
        }
        return Task.CompletedTask;
    }

    public Task CloseAsync()
    {
        Dispose();
        return Task.CompletedTask;
    }

    public void Dispose() => _socket.Dispose();

    private sealed class SocketHandle : SafeHandleZeroOrMinusOneIsInvalid
    {
        public SocketHandle(nint pointer) : base(ownsHandle: true) => SetHandle(pointer);

        protected override bool ReleaseHandle()
        {
            bale_core_events_free(handle);
            return true;
        }
    }

    private sealed class SocketEvents
    {
        public readonly TaskCompletionSource<string?> Opened = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public readonly Channel<string> Messages = Channel.CreateUnbounded<string>(new UnboundedChannelOptions
        {
            SingleWriter = true,
            SingleReader = true
        });
        public int Code;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static unsafe void OnEvent(nint context, int kind, int code, byte* text, nuint length)
    {
        var handle = GCHandle.FromIntPtr(context);
        var events = (SocketEvents)handle.Target!;
        switch (kind)
        {
            case 0:
                events.Opened.TrySetResult(text is null ? null : Encoding.UTF8.GetString(text, (int)length));
                break;
            case 1:
                handle.Free();
                events.Opened.TrySetException(new HomeEventsConnectException(code == 0 ? null : code,
                    new IOException("The events socket upgrade failed.")));
                break;
            case 2:
                events.Messages.Writer.TryWrite(Encoding.UTF8.GetString(text, (int)length));
                break;
            case 3:
                Volatile.Write(ref events.Code, code);
                handle.Free();
                events.Messages.Writer.TryComplete();
                break;
        }
    }

    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_events_open(byte* request, nuint length,
        delegate* unmanaged[Cdecl]<nint, int, int, byte*, nuint, void> callback, nint context, out nint socket);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_events_send(SocketHandle socket, byte* text, nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_events_free(nint socket);
}
