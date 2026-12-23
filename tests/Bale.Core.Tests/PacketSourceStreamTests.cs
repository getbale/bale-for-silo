using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Account = Bale.Core.Auth.Account;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

public sealed class PacketSourceStreamTests
{
    [Fact]
    public async Task OpenReportsPositionsAndState()
    {
        using var fake = new Fake();
        using var stream = await fake.Open();
        Assert.NotEqual(0, stream.Source);
        Assert.Equal(1.5, stream.LandedSeconds);
        Assert.Equal(2.5, stream.ListPositionSeconds);
        Assert.Equal(13, stream.DurationSeconds);
        Assert.Equal("phase 3 status 0 net 0 queued 789 ms", stream.State);
        Assert.Equal(123, stream.BufferedBytes);
        Assert.Equal(0, stream.Read(new byte[1]));
        Assert.Equal(0, stream.CreateNativeInputStream());
    }

    [Fact]
    public async Task OpenFailureCarriesStatusAndNetworkCode()
    {
        using var fake = new Fake(openStatus: -4);
        var error = await Assert.ThrowsAsync<PacketSourceOpenException>(() => fake.Open());
        Assert.Equal(-4, error.Status);
        Assert.Equal(-1500, error.NetError);
        Assert.Equal(new[] { "cancel", "release", "released" }, fake.Events);
    }

    [Fact]
    public async Task EmptyOpenIsACompletedStreamWithoutASource()
    {
        using var fake = new Fake(openStatus: 2);
        using var stream = await fake.Open();
        Assert.True(stream.EndedWithoutMedia);
        Assert.True(stream.Completed);
        Assert.False(stream.Faulted);
        Assert.Equal(0, stream.Source);
    }

    [Fact]
    public async Task CancellationClosesAndUnblocksWaitOpenBeforeRelease()
    {
        using var fake = new Fake(blockOpen: true);
        using var ct = new CancellationTokenSource();
        var pending = fake.Open(ct.Token);
        try
        {
            await fake.Entered.Task.WaitAsync(TimeSpan.FromSeconds(15));
        }
        finally
        {
            await ct.CancelAsync();
        }
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => pending.WaitAsync(TimeSpan.FromSeconds(5)));
        Assert.Equal(new[] { "cancel", "release", "released" }, fake.Events);
    }

    [Fact]
    public async Task HoldDefersDestroyButDoesNotDeferCancel()
    {
        using var fake = new Fake();
        using var stream = await fake.Open();
        using var hold = stream.Hold();
        stream.Dispose();
        Assert.Equal(new[] { "cancel" }, fake.Events);
        Assert.Throws<ObjectDisposedException>(() => stream.Hold());
        hold.Dispose();
        hold.Dispose();
        Assert.Equal(new[] { "cancel", "release", "released" }, fake.Events);
    }

    [Theory]
    [InlineData(-2, true)]
    [InlineData(-3, true)]
    [InlineData(-9, true)]
    [InlineData(-4, false)]
    [InlineData(-5, false)]
    [InlineData(1, false)]
    public async Task ContentFailureKeepsItsFinalStatusThroughDispose(int status, bool expected)
    {
        using var fake = new Fake();
        using var stream = await fake.Open();
        fake.Status = status;
        Assert.Equal(expected, stream.ContentFailed);
        stream.Dispose();
        Assert.Equal(expected, stream.ContentFailed);
        Assert.Contains($"status {status}", stream.State, StringComparison.Ordinal);
    }

    [Fact]
    public async Task StoppingTheReadsClosesTheSourceOnceItIsOpenAndNeverAfterDispose()
    {
        using var fake = new Fake();
        using var stream = await fake.Open();
        Assert.DoesNotContain("cancel", fake.Events);
        stream.StopReading();
        Assert.Contains("cancel", fake.Events);
        stream.Dispose();
        var events = fake.Events.Count;
        stream.StopReading();
        Assert.Equal(events, fake.Events.Count);
    }

    private sealed unsafe class Fake : IDisposable
    {
        private static Fake? _creating;
        private readonly LoopbackMediaServer _server = new([1]);
        private readonly SiloClient _client;
        private readonly nint _table;
        private nint _context;
        private delegate* unmanaged[Cdecl]<nint, void> _released;
        private readonly int _openStatus;
        private readonly bool _blockOpen;
        private readonly TaskCompletionSource _cancelled = new(TaskCreationOptions.RunContinuationsAsynchronously);
        internal readonly TaskCompletionSource Entered = new(TaskCreationOptions.RunContinuationsAsynchronously);
        internal readonly List<string> Events = new();
        internal volatile int Status;

        internal Fake(int openStatus = 0, bool blockOpen = false)
        {
            _openStatus = openStatus;
            _blockOpen = blockOpen;
            _client = new SiloClient(_server.Uri, PlaybackTestSupport.Identity);
            _client.SignIn(new TokenPair
            {
                AccessToken = "synthetic", RefreshToken = "synthetic", ExpiresIn = 3600,
                User = new Account { Id = "account" },
            }, profileId: "profile", profileToken: "synthetic");
            var table = (Api*)NativeMemory.AllocZeroed((nuint)sizeof(Api));
            *table = new Api
            {
                Size = (uint)sizeof(Api), Version = 1, Create = &Create, WaitOpen = &WaitOpen,
                Track = &Track, Read = &Read, Seek = &Seek, State = &State, InterruptRead = &InterruptRead,
                Cancel = &Cancel, Retain = &Ignore, Release = &Release, FreePacket = &Ignore,
            };
            _table = (nint)table;
            _creating = this;
        }

        internal Task<PacketSourceStream> Open(CancellationToken ct = default)
        {
            var plan = new PlaybackPlan
            {
                Delivery = "server_remux_hls",
                Stream = new StreamV3 { Url = "/api/v2/stream/test/list", Protocol = "hls" },
                Source = new PlaybackSource { DurationSeconds = 13, VideoCodec = "hevc", AudioCodec = "aac", Container = "mkv" },
            };
            return _client.Playback.OpenMedia(plan).OpenPacketSourceAsync(_table, 2, 1, ct);
        }

        private static Fake From(nint source) => (Fake)GCHandle.FromIntPtr(source).Target!;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Create(nint url, Net* net, nint config, nint* source)
        {
            var fake = _creating!;
            fake._context = net->Context;
            fake._released = net->Released;
            *source = GCHandle.ToIntPtr(GCHandle.Alloc(fake));
            return 0;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int WaitOpen(nint source, Info* info)
        {
            var fake = From(source);
            fake.Entered.TrySetResult();
            if (fake._blockOpen)
            {
                fake._cancelled.Task.Wait(TimeSpan.FromSeconds(30));
                return -7;
            }
            fake.Status = fake._openStatus;
            if (fake._openStatus == 0)
            {
                info->Tracks = 2;
                info->Landed = 1_500_000;
                info->ListPosition = 2_500_000;
                info->Duration = 13_000_000;
            }
            return fake._openStatus;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void State(nint source, LibraryState* state)
        {
            var fake = From(source);
            state->Phase = 3;
            state->Status = fake.Status;
            state->NetError = fake.Status == -4 ? -1500 : 0;
            state->QueuedBytes = 123;
            state->QueuedUs = 789_000;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Cancel(nint source)
        {
            var fake = From(source);
            fake.Events.Add("cancel");
            fake.Status = -7;
            fake._cancelled.TrySetResult();
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Release(nint source)
        {
            var fake = From(source);
            fake.Events.Add("release");
            fake._released(fake._context);
            fake.Events.Add("released");
            GCHandle.FromIntPtr(source).Free();
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Track(nint source, uint index, nint track) => -1;
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Read(nint source, nint packet) => -1;
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Seek(nint source, long target, ulong tolerance, nint landed) => -1;
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void InterruptRead(nint source, int on) { }
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Ignore(nint pointer) { }

        public void Dispose()
        {
            _creating = null;
            NativeMemory.Free((void*)_table);
            _client.Dispose();
            _server.Dispose();
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct Api
    {
        public uint Size, Version;
        public delegate* unmanaged[Cdecl]<nint, Net*, nint, nint*, int> Create;
        public delegate* unmanaged[Cdecl]<nint, Info*, int> WaitOpen;
        public delegate* unmanaged[Cdecl]<nint, uint, nint, int> Track;
        public delegate* unmanaged[Cdecl]<nint, nint, int> Read;
        public delegate* unmanaged[Cdecl]<nint, long, ulong, nint, int> Seek;
        public delegate* unmanaged[Cdecl]<nint, LibraryState*, void> State;
        public delegate* unmanaged[Cdecl]<nint, int, void> InterruptRead;
        public delegate* unmanaged[Cdecl]<nint, void> Cancel, Retain, Release, FreePacket;
        public ulong Reserved1, Reserved2;
    }

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct Net
    {
        public uint Size;
        public nint Context, Open, Read, FinalUri, Close, Interrupt;
        public delegate* unmanaged[Cdecl]<nint, void> Released;
        public ulong Reserved1, Reserved2;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Info
    {
        public uint Size, Tracks;
        public long Landed, ListPosition, Duration;
        public ulong Reserved1, Reserved2;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct LibraryState
    {
        public uint Size, Phase;
        public int Status;
        public long NetError;
        public ulong QueuedBytes, QueuedUs, Reserved1, Reserved2;
    }
}
