#if DEBUG_SERVER
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Windows.ApplicationModel.Core;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;

namespace Bale.Xbox.Services;

/// <summary>
/// IMFMediaEngine rendering mode (windowless swap chain) on a full-screen SwapChainPanel: the one
/// lower-level path that keeps the system HDR10 / Dolby Vision presentation (docs/player-plan.md).
/// Debug only. The engine runs on its own thread in bale_gpu.dll, which also sets its swap chain handle
/// on the panel (ISwapChainPanelNative2) when called back here on the UI thread.
/// Open and Close on the UI thread; Run on a dedicated thread.
/// </summary>
internal sealed class DebugEnginePresent
{
    private Popup? _popup;
    private SwapChainPanel? _view;
    private DisplayHdrOutput? _hdr;
    private uint _width;
    private uint _height;
    /// <summary>The panel's raw size for the engine thread: width &lt;&lt; 32 | height.</summary>
    private long _size;
    private Windows.Graphics.Display.DisplayInformation? _display;
    private Windows.Graphics.Display.Core.HdmiDisplayInformation? _hdmi;

    /// <summary>The panel's IInspectable (owned reference), or 0.</summary>
    private nint _panel;

    internal bool IsOpen => _panel != 0 || _popup is not null || _hdr is not null;

    internal async Task<string> OpenAsync(bool hdr)
    {
        var before = DisplayHdrOutput.CurrentModeText();
        var switched = "not requested";
        if (hdr)
        {
            _hdr = new DisplayHdrOutput();
            switched = await _hdr.TryEnableHdr10Async() ? "switched to HDR10" : "not switched";
        }
        _view = new SwapChainPanel();
        var bounds = Window.Current.Bounds;
        var root = new Grid { Width = bounds.Width, Height = bounds.Height };
        // The panel keeps its raw-pixel layout and scale-back transform (Layout).
        var panelCanvas = new Canvas();
        panelCanvas.Children.Add(_view);
        root.Children.Add(panelCanvas);
        _popup = new Popup { Child = root, IsOpen = true };
        var layout = Layout();
        _display = Windows.Graphics.Display.DisplayInformation.GetForCurrentView();
        _display.DpiChanged += OnDisplayChanged;
        Window.Current.SizeChanged += OnWindowSizeChanged;
        try
        {
            _hdmi = Windows.Graphics.Display.Core.HdmiDisplayInformation.GetForCurrentView();
            if (_hdmi is not null) _hdmi.DisplayModesChanged += OnHdmiModesChanged;
        }
        catch { _hdmi = null; }
        // An owned IInspectable of the panel; Rust takes ISwapChainPanelNative2 from it.
        _panel = WinRT.MarshalInspectable<object>.FromManaged(_view);
        return $"Display before: {before}\nHDR request: {switched}\n" + layout;
    }

    /// <summary>
    /// Sizes the panel to the screen in raw pixels (the HDMI output, 3840x2160 on a 4K mode) and scales it
    /// back to view pixels: a SwapChainPanel maps swap chain pixels to view pixels, so otherwise only the
    /// top-left part of the engine's raw-pixel swap chain would show. UI thread.
    /// </summary>
    private string Layout()
    {
        if (_view is not { } view) return string.Empty;
        var bounds = Window.Current.Bounds;
        var display = Windows.Graphics.Display.DisplayInformation.GetForCurrentView();
        var width = display.ScreenWidthInRawPixels;
        var height = display.ScreenHeightInRawPixels;
        if (width == 0 || height == 0 || bounds.Width <= 0 || bounds.Height <= 0)
        {
            width = (uint)Math.Max(1, Math.Round(bounds.Width * display.RawPixelsPerViewPixel));
            height = (uint)Math.Max(1, Math.Round(bounds.Height * display.RawPixelsPerViewPixel));
        }
        view.Width = width;
        view.Height = height;
        view.RenderTransform = new Windows.UI.Xaml.Media.ScaleTransform { ScaleX = bounds.Width / width, ScaleY = bounds.Height / height };
        _width = width;
        _height = height;
        Volatile.Write(ref _size, ((long)width << 32) | height);
        return $"Panel: {bounds.Width:0}x{bounds.Height:0} view pixels, {width}x{height} raw (screen)\n";
    }

    private void OnDisplayChanged(Windows.Graphics.Display.DisplayInformation sender, object args) => Relayout();

    private void OnHdmiModesChanged(Windows.Graphics.Display.Core.HdmiDisplayInformation sender, object args) =>
        _ = CoreApplication.MainView.CoreWindow.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, Relayout);

    private void OnWindowSizeChanged(object sender, WindowSizeChangedEventArgs e) => Relayout();

    private void Relayout()
    {
        var text = Layout();
        if (text.Length > 0) Log.Info("playtest-present: relayout " + text.TrimEnd());
    }

    /// <summary>Polled by the engine thread: the current raw panel size.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static ulong Size(nint context)
    {
        try { return GCHandle.FromIntPtr(context).Target is DebugEnginePresent host ? (ulong)Volatile.Read(ref host._size) : 0; }
        catch { return 0; }
    }

    /// <summary>Plays a URL the engine fetches itself (public media only: no headers).</summary>
    internal unsafe string Run(Uri uri, int seconds, string? target)
    {
        try
        {
            var abi = bale_gpu_abi_version();
            if (abi != DebugRustProbe.EngineAbi) return $"Rust GPU layer ABI {abi} (expected {DebugRustProbe.EngineAbi}) MISMATCH\n";
            var url = uri.AbsoluteUri;
            var format = target ?? string.Empty;
            var buffer = new byte[16 * 1024];
            var self = GCHandle.Alloc(this);
            try
            {
                uint written;
                fixed (char* text = url)
                fixed (char* targetText = format)
                fixed (byte* report = buffer)
                    written = bale_gpu_engine_present(text, (uint)url.Length, (uint)seconds, targetText, (uint)format.Length,
                        _width, _height, &Attach, &Size, GCHandle.ToIntPtr(self), report, (uint)buffer.Length);
                return System.Text.Encoding.UTF8.GetString(buffer, 0, (int)Math.Min(written, (uint)buffer.Length));
            }
            finally { self.Free(); }
        }
        catch (Exception ex)
        {
            // Type and HRESULT only: never the message.
            return $"Present probe: FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})\n";
        }
    }

    /// <summary>Called on the engine thread with the swap chain handle: Rust sets it on the panel, on the UI thread.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int Attach(nint context, nint handle)
    {
        try
        {
            if (GCHandle.FromIntPtr(context).Target is not DebugEnginePresent host || host._panel == 0) return unchecked((int)0x80004003);
            var hr = unchecked((int)0x8000FFFF);
            CoreApplication.MainView.CoreWindow.Dispatcher.RunAsync(CoreDispatcherPriority.High,
                () => hr = bale_gpu_panel_set_swap_chain_handle(host._panel, handle)).AsTask().Wait(TimeSpan.FromSeconds(5));
            return hr;
        }
        catch (Exception ex) { return ex.HResult; }
    }

    internal async Task<string> CloseAsync()
    {
        if (_display is { } display) display.DpiChanged -= OnDisplayChanged;
        _display = null;
        Window.Current.SizeChanged -= OnWindowSizeChanged;
        if (_hdmi is { } hdmi) hdmi.DisplayModesChanged -= OnHdmiModesChanged;
        _hdmi = null;
        if (_popup is { } popup) popup.IsOpen = false;
        _popup = null;
        _view = null;
        if (_panel != 0)
        {
            Marshal.Release(_panel);
            _panel = 0;
        }
        var restored = "nothing to restore";
        if (_hdr is { } output)
        {
            await output.RestoreAsync();
            _hdr = null;
            restored = "restore requested";
        }
        return $"HDR restore: {restored}\nDisplay after: {DisplayHdrOutput.CurrentModeText()}\n";
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern uint bale_gpu_abi_version();

    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_gpu_panel_set_swap_chain_handle(nint panel, nint handle);

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe uint bale_gpu_engine_present(char* url, uint urlLength, uint seconds, char* target, uint targetLength,
        uint width, uint height, delegate* unmanaged[Cdecl]<nint, nint, int> attach, delegate* unmanaged[Cdecl]<nint, ulong> size,
        nint context, byte* report, uint reportCapacity);
}
#endif
