using System.Text.Json;
using Bale.Core.Native;
using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// Once Home rests, AV1's and the tone map's GPU programs are built ahead of the title that will need them (host.rs's
/// <c>PrepareAtRest</c>). A button counts wherever it was pressed, also in the shell's bar.
/// </summary>
public sealed partial class RustAppPage
{
    // Made when first asked for; looks twice a second whether the page rests, until it has rested once.
    private DispatcherTimer? _rest;
    private long _restSince, _restMs;
    private Av1Title? _restAv1;

    private void PrepareAtRest(JsonElement request)
    {
        if (Rav1gPrewarm.Requested && !ToneMapPrepare.Wanted) return;
        _restSince = Environment.TickCount64;
        _restMs = request.GetProperty("after_ms").GetInt64();
        _restAv1 = request.GetProperty("av1") is { ValueKind: JsonValueKind.Object } av1 ? new Av1Title(Text(av1, "resolution"), Text(av1, "hdr")) : null;
        if (_rest is null)
        {
            _rest = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
            _rest.Tick += (_, _) => OnRest();
        }
        _rest.Start();
    }

    private void OnRest()
    {
        if (Environment.TickCount64 - Math.Max(_restSince, UiCollection.LastInput) < _restMs) return;
        _rest?.Stop();
        Rav1gPrewarm.ForHome(_restAv1);
        ToneMapPrepare.ForHome();
    }
}
