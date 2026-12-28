namespace Bale.Core.Tests;

// Source/interop guards only; the Windows build compiles the projection and the Rust tests check ABI layout.
public class NativeFrameDeliveryTests
{
    [Fact]
    public void NativeBackendHasNoManagedSampleEventsOrForcedCollections()
    {
        var source = Read("NativeFrameDelivery.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        Assert.Contains("partial class NativeFrameDelivery : IDisposable", source);
        Assert.Contains("private const uint ExpectedAbi = 18;", source);
        Assert.Contains("bale_gpu_abi_version() != ExpectedAbi", source);
        Assert.Contains("[StructLayout(LayoutKind.Sequential)]", source);
        foreach (var field in new[] { "uint Kind", "uint Flags", "double NowMilliseconds", "long Timestamp", "long Duration", "long Position" })
            Assert.Contains("public " + field + ";", source);
        Assert.Contains("((WinRT.IWinRTObject)source).NativeObject.ThisPtr", source);
        Assert.Contains("((WinRT.IWinRTObject)session).NativeObject.ThisPtr", source);
        Assert.DoesNotContain(".SampleRequested", source);
        Assert.DoesNotContain("GC.Collect(", source);
        Assert.DoesNotContain("Environment.TickCount", source);
        Assert.DoesNotContain("ex.Message", source);
    }

    [Fact]
    public void DrainThreadUsesPreallocatedBuffersAndTheQpcClockForRead()
    {
        var source = Read("NativeFrameDelivery.cs.txt");
        Assert.Contains("FrameRecord[] _records = new FrameRecord[DrainCapacity]", source);
        Assert.Contains("IsBackground = true, Name = \"bale-frame-drain\"", source);
        Assert.Contains("_stop.WaitOne(250)", source);
        Assert.Contains("fixed (FrameRecord* records = _records)", source);
        Assert.Contains("while (count == DrainCapacity)", source);
        Assert.Contains("_processor.Read(_session.Position, (long)NowMilliseconds)", source);
        Assert.Contains("Stopwatch.GetTimestamp() * (1000.0 / Stopwatch.Frequency)", source);
        Assert.Contains("seeking ? 3u : 4u", source);
        Assert.Contains("bale_frame_observer_status(_observer)", source);
        Assert.Contains("if (dropped != 0) { Unavailable(FailureHResult); return; }", source);
        Assert.Contains("Interlocked.Exchange(ref _unavailable, 1)", source);
        Assert.Contains("native frame delivery unavailable hr=0x", source);
    }

    [Fact]
    public void DescriptorIsProjectedOnceAndTheWorkerOwnsBoundedShutdownCleanup()
    {
        var source = Read("NativeFrameDelivery.cs.txt");
        Assert.Contains("record.Kind == 1 && !_descriptorRead", source);
        Assert.Contains("_descriptorRead = true;", source);
        Assert.Contains("bale_frame_observer_video_descriptor(_observer)", source);
        Assert.Contains("WinRT.MarshalInspectable<object>.FromAbi(pointer)", source);
        Assert.Contains("finally { if (pointer != 0) Marshal.Release(pointer); }", source);
        Assert.Contains("Interlocked.Exchange(ref _disposed, 1)", source);
        Assert.Contains("_stop.Set()", source);
        Assert.Contains("_thread.Join(1000)", source);
        Assert.Contains("bale_frame_observer_destroy(_observer)", source);
        Assert.Contains("GC.KeepAlive(_source)", source);
        Assert.Contains("GC.KeepAlive(_session)", source);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));

    [Fact]
    public void SoftwareObserverIsPassiveAndDebugOnly()
    {
        var observer = Read("NativeFrameDelivery.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", observer);
        Assert.Contains("source.GetMediaStreamSource()", observer);
        // Native AOT returns the descriptor as a plain IInspectable wrapper: a C# type test is
        // always false there (0.1.243 console log), so the descriptor must QueryInterface.
        Assert.DoesNotContain("is not VideoStreamDescriptor", observer);
        Assert.Contains("WinRT.CastExtensions.As<VideoStreamDescriptor>(", observer);
        Assert.Contains(".EncodingProperties.Subtype", observer);
        Assert.Contains("public string? OutputPixelFormat", observer);
        Assert.Contains("_processor = new(collectAheadStatistics: collectAheadStatistics)", observer);
        Assert.DoesNotContain("args.Request.Sample =", observer);
        Assert.DoesNotContain("sample.Buffer", observer);
        Assert.DoesNotContain("ex.Message", observer);
    }

    /// <summary>The trace itself: native/bale-app/src/film_measures/frame_reading.rs and native/bale-core/src/frames/tests.rs.</summary>
    [Fact]
    public void TheFrameTraceIsRustsAndDispatchedSafely()
    {
        var endpoint = Read("DebugServer.Stats.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", endpoint);
        Assert.Contains("FrameTraceAsync(bool reset = false) => OnStatsUiAsync", endpoint);
        Assert.Contains("ReadFrameTrace(reset) is { } trace ? (\"200 OK\", trace) : (\"409 Conflict\", \"no active player page\\n\")", endpoint);
        Assert.Contains("bale_debug_server_frame_trace(reset ? 1u : 0u,", endpoint);
        Assert.DoesNotContain("ex.Message", endpoint);
        var routes = Read("DebugServer.cs.txt");
        Assert.Contains("/frame-trace", DebugRoutes.KeysOnce);
        var get = routes[routes.IndexOf("case (\"GET\", \"/frame-trace\")", StringComparison.Ordinal)
            ..routes.IndexOf("case (\"POST\", \"/frame-trace\")", StringComparison.Ordinal)];
        Assert.Contains("if (query.Count != 0)", get);
        Assert.Contains("\"400 Bad Request\"", get);
        Assert.Contains("return await FrameTraceAsync()", get);
        var post = routes[routes.IndexOf("case (\"POST\", \"/frame-trace\")", StringComparison.Ordinal)
            ..routes.IndexOf("case (\"GET\", \"/stats-rows\")", StringComparison.Ordinal)];
        Assert.Contains("query.Keys.Any(key => key is not \"action\")", post);
        Assert.Contains("query.GetValueOrDefault(\"action\") != \"reset\"", post);
        Assert.Contains("\"400 Bad Request\"", post);
        Assert.Contains("return await FrameTraceAsync(reset: true)", post);
    }
}
