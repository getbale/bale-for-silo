using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// Asks the console's D3D11 video device which decoder profiles it has and how large a picture
/// each accepts. Production decode claims follow this report (ConsoleEvidence.ForHardware), and the
/// debug <c>caps gpu</c> output prints the same walk. D3D11 only: the D3D12 video query removed the
/// device on a Series X in app mode (docs/player-plan.md).
/// </summary>
internal static class HardwareDecodeProbe
{
    private const uint ExpectedAbi = 1;
    private const byte Size1080p = 1 << 0;
    private const byte Size4K = 1 << 1;
    private const byte Size8K = 1 << 2;
    private const uint TraceBeforeDeviceCreation = 1;
    private const uint TraceBeforeProfileLoop = 2;
    private const uint TraceBeforeComRelease = 3;

    internal sealed record FormatSizes(string Name, int Format, IReadOnlyList<(string Name, int Width, int Height)> Sizes);

    internal sealed record ProfileFormats(Guid Profile, IReadOnlyList<FormatSizes> Formats);

    /// <summary>
    /// What the walk got through. Error is a HRESULT that stopped the whole walk (device, video device
    /// or profile count); the earlier parts stay filled in. ProfileErrors are single profiles whose
    /// query failed: the walk skips them and carries on.
    /// </summary>
    internal sealed record Report(int? FeatureLevel, uint? ProfileCount, IReadOnlyList<ProfileFormats> Profiles, int? Error,
        IReadOnlyList<(uint Index, Guid? Profile, int HResult)>? ProfileErrors = null);

    // DXGI_FORMAT_NV12 and DXGI_FORMAT_P010: 8-bit and 10-bit 4:2:0 decoder output.
    internal static readonly (string Name, int Format)[] OutputFormats =
    [
        ("NV12", HardwareDecodeLimits.Nv12),
        ("P010", HardwareDecodeLimits.P010),
    ];

    internal static readonly (string Name, uint Width, uint Height)[] Sizes =
    [
        ("1080p", 1920, 1080),
        ("4K", 3840, 2160),
        ("8K", 7680, 4320),
    ];

    // One probe per process, on a pool thread so launch does not wait for the device.
    private static readonly Lazy<Task<HardwareDecodeLimits?>> Probe = new(() => Task.Run(Detect));

    /// <summary>
    /// The cached limits, started on first use (App launch). Null means the probe failed or found
    /// nothing, and the claims fall back to the fixed 1080p baseline. The task never faults.
    /// </summary>
    internal static Task<HardwareDecodeLimits?> Limits => Probe.Value;

    private static HardwareDecodeLimits? Detect()
    {
        try
        {
            var report = Enumerate();
            // HRESULTs only, never exception text.
            foreach (var (index, profile, hr) in report.ProfileErrors ?? [])
                Log.Info($"decode probe: profile {index} {(profile is { } guid ? HardwareDecodeLimits.ProfileName(guid) : "unknown")} failed hr=0x{unchecked((uint)hr):X8}; skipped");
            if (report.Error is { } error)
                Log.Info($"decode probe: walk stopped hr=0x{unchecked((uint)error):X8} after {report.Profiles.Count} profiles");
            var partial = report.Error is not null || report.ProfileErrors is { Count: > 0 };
            var limits = HardwareDecodeLimits.FromAcceptedSizes(report.Profiles.SelectMany(profile =>
                profile.Formats.SelectMany(format => format.Sizes.Select(size => (profile.Profile, format.Format, size.Width, size.Height)))))
                with { Partial = partial };
            if (limits.IsEmpty)
            {
                Log.Info("decode probe: no decoder sizes; using the 1080p baseline claims");
                return null;
            }
            // A partial walk keeps what it measured; missing H.264/HEVC fall back to the 1080p baseline
            // (ConsoleEvidence.BuildVideoDecode) and missing VP9/VC-1/MPEG-2 stay unclaimed.
            if (partial) Log.Info("decode probe: partial; keeping the measured profiles");
            Log.Info($"decode probe: h264={Height(limits.H264)} hevc={Height(limits.HevcMain)}/{Height(limits.HevcMain10)}"
                + $" vp9={Height(limits.Vp9Profile0)}/{Height(limits.Vp9Profile2)}"
                + $" vc1={Height(limits.Vc1)} mpeg2={Height(limits.Mpeg2)}");
            return limits;
        }
        catch
        {
            Log.Info("decode probe: failed; using the 1080p baseline claims");
            return null;
        }

        static string Height(DecodeSize? size) => size is { } value ? $"{value.Height}p" : "none";
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DecodeProbeProfile
    {
        public Guid Profile;
        public byte Nv12Supported;
        public byte Nv12Sizes;
        public byte P010Supported;
        public byte P010Sizes;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DecodeProbeProfileError
    {
        public uint Index;
        public uint HasProfile;
        public Guid Profile;
        public int HResult;
    }

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct DecodeProbeReport
    {
        public uint AbiVersion;
        public uint HasFeatureLevel;
        public int FeatureLevel;
        public uint HasProfileCount;
        public uint ProfileCount;
        public uint HasError;
        public int Error;
        public uint Pad;
        public DecodeProbeProfile* Profiles;
        public uint ProfilesLen;
        public uint ProfileErrorsLen;
        public DecodeProbeProfileError* ProfileErrors;
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern uint bale_gpu_decode_probe_abi_version();

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe int bale_gpu_decode_probe(
        delegate* unmanaged[Cdecl]<uint, uint, nint, void> trace,
        nint traceContext,
        DecodeProbeReport* outReport);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe void bale_gpu_decode_probe_release(DecodeProbeReport* report);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnTrace(uint stage, uint value, nint context)
    {
        if (context == 0) return;
        try
        {
            if (GCHandle.FromIntPtr(context).Target is not Action<string> trace) return;
            var step = stage switch
            {
                TraceBeforeDeviceCreation => "before device creation",
                TraceBeforeProfileLoop => $"before profile loop ({value} profiles)",
                TraceBeforeComRelease => "before COM release",
                _ => null,
            };
            if (step is not null) trace(step);
        }
        catch
        {
            // Never unwind across the native C ABI boundary.
        }
    }

    /// <summary>
    /// Walks every decoder profile, its NV12/P010 output support and which of 1080p, 4K and 8K has
    /// a decoder configuration, via typed Rust (<c>bale_gpu.dll</c>). Creates its own hardware
    /// device, trims it, and releases it before returning; never throws. <paramref name="trace"/>
    /// gets a fixed step name before each native stage (debug crash breadcrumbs).
    /// </summary>
    internal static unsafe Report Enumerate(Action<string>? trace = null)
    {
        int? level = null;
        uint? profileCount = null;
        var profiles = new List<ProfileFormats>();
        var profileErrors = new List<(uint Index, Guid? Profile, int HResult)>();
        int? error = null;
        DecodeProbeReport nativeReport = default;
        GCHandle traceHandle = default;
        try
        {
            if (bale_gpu_decode_probe_abi_version() != ExpectedAbi)
                return new(null, null, profiles, unchecked((int)0x80004002), profileErrors);

            delegate* unmanaged[Cdecl]<uint, uint, nint, void> traceFn = null;
            nint traceContext = 0;
            if (trace is not null)
            {
                traceHandle = GCHandle.Alloc(trace);
                traceFn = &OnTrace;
                traceContext = GCHandle.ToIntPtr(traceHandle);
            }

            var hr = bale_gpu_decode_probe(traceFn, traceContext, &nativeReport);
            if (nativeReport.HasFeatureLevel != 0) level = nativeReport.FeatureLevel;
            if (nativeReport.HasProfileCount != 0) profileCount = nativeReport.ProfileCount;
            if (nativeReport.HasError != 0) error = nativeReport.Error;
            else if (hr < 0) error = hr;

            if (nativeReport.Profiles != null)
            {
                for (uint i = 0; i < nativeReport.ProfilesLen; i++)
                {
                    var item = nativeReport.Profiles[i];
                    var formats = new List<FormatSizes>(2);
                    if (item.Nv12Supported != 0)
                        formats.Add(new("NV12", HardwareDecodeLimits.Nv12, DecodeSizes(item.Nv12Sizes)));
                    if (item.P010Supported != 0)
                        formats.Add(new("P010", HardwareDecodeLimits.P010, DecodeSizes(item.P010Sizes)));
                    profiles.Add(new(item.Profile, formats));
                }
            }

            if (nativeReport.ProfileErrors != null)
            {
                for (uint i = 0; i < nativeReport.ProfileErrorsLen; i++)
                {
                    var item = nativeReport.ProfileErrors[i];
                    profileErrors.Add((item.Index, item.HasProfile != 0 ? item.Profile : null, item.HResult));
                }
            }
        }
        catch (Exception ex)
        {
            error = ex.HResult;
        }
        finally
        {
            if (nativeReport.Profiles != null || nativeReport.ProfileErrors != null)
                bale_gpu_decode_probe_release(&nativeReport);
            if (traceHandle.IsAllocated)
                traceHandle.Free();
        }
        return new(level, profileCount, profiles, error, profileErrors);
    }

    private static List<(string Name, int Width, int Height)> DecodeSizes(byte mask)
    {
        var sizes = new List<(string Name, int Width, int Height)>(3);
        if ((mask & Size1080p) != 0) sizes.Add(("1080p", 1920, 1080));
        if ((mask & Size4K) != 0) sizes.Add(("4K", 3840, 2160));
        if ((mask & Size8K) != 0) sizes.Add(("8K", 7680, 4320));
        return sizes;
    }
}
