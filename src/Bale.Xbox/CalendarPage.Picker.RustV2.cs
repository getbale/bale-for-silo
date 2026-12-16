#if DEBUG_SERVER
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private ContainerVisual? _rustPickerContainer;

    private void RustPickerFocusChanged(Control target)
    {
        if (_rustPickerContainer is null) return;
        _pickerFocus = target;
        SendRustPicker();
    }

    /// <summary>Rust paints over the shell, in the picker overlay's coordinates. The buttons still own focus and input.</summary>
    private void SendRustPicker()
    {
        if (!DebugRustCalendar.Enabled || _rust is not { IsOpen: true } rust || !IsPickerOpen
            || _pickerFocus is null || _pickerCells.Count == 0)
            return;

        var title = _pickerFocus is Button button ? _pickerTitles.IndexOf(button) : -1;
        var cell = PickerCellIndex();
        if (title < 0 && cell < 0 && !ReferenceEquals(_pickerFocus, PickerToday)) return;

        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("level", _pickerLevel switch
            {
                CalendarPickerLevel.Days => "days",
                CalendarPickerLevel.Months => "months",
                _ => "years",
            });
            json.WriteString("zone", title >= 0 ? "title" : cell >= 0 ? "cell" : "today");
            json.WriteNumber("index", Math.Max(0, Math.Max(title, cell)));
            json.WriteString("decade", PickerDecade.Text);
            json.WriteString("today", PickerToday.Content as string);
            json.WriteStartArray("titles");
            foreach (var heading in _pickerTitles) json.WriteStringValue(heading.Content as string);
            json.WriteEndArray();
            json.WriteStartArray("weekdays");
            foreach (var day in PickerWeekdays.Children.OfType<TextBlock>()) json.WriteStringValue(day.Text);
            json.WriteEndArray();
            json.WriteStartArray("cells");
            for (int i = 0; i < _pickerCells.Count; i++)
            {
                var day = _pickerCells[i];
                json.WriteStartObject();
                json.WriteString("label", _pickerButtons[i].Content as string);
                json.WriteNumber("opacity", _pickerButtons[i].Opacity);
                json.WriteBoolean("today", day.Today);
                json.WriteBoolean("origin", CalendarDayViewState.IsPickerOrigin(day.Date, _pickerOrigin, _pickerLevel));
                json.WriteBoolean("release", _pickerLevel == CalendarPickerLevel.Days && !day.Dim && PickerHasRelease(day.Date));
                json.WriteEndObject();
            }
            json.WriteEndArray();
            var ink = ((SolidColorBrush)ReleaseInk()).Color;
            json.WriteNumber("release_ink", (uint)ink.A << 24 | (uint)ink.R << 16 | (uint)ink.G << 8 | ink.B);
            json.WriteNumber("pad", Tokens.GapSmall);
            json.WriteNumber("tab", Tokens.TabHeight);
            json.WriteNumber("weekday_line", Tokens.Caption.LineHeight);
            json.WriteNumber("day_width", Tokens.CalendarPickerCellWidth);
            json.WriteNumber("day_gap", Tokens.CalendarPickerCellGap);
            json.WriteNumber("left", Tokens.ContentLeft);
            json.WriteNumber("top", Tokens.CalendarHeaderTop + Tokens.TabHeight + Tokens.GapSmall);
            json.WriteNumber("radius", Tokens.PanelRadius);
            json.WriteNumber("divider", Tokens.Unit / 2);
            json.WriteNumber("shadow_opacity", LayoutColors.FloatingSurfaceShadowOpacity);
            json.WriteNumber("shadow_blur", Tokens.FloatingSurfaceShadowBlur);
            json.WriteNumber("shadow_y", Tokens.FloatingSurfaceShadowOffsetY);
            json.WriteNumber("scrim", LayoutTokens.MenuScrimOpacity);
            json.WriteNumber("origin_opacity", LayoutTokens.CalendarPickerOriginOpacity);
            json.WriteEndObject();
        }

        var bounds = Window.Current.Bounds;
        var width = PickerOverlay.ActualWidth >= 1 ? PickerOverlay.ActualWidth : bounds.Width;
        var height = PickerOverlay.ActualHeight >= 1 ? PickerOverlay.ActualHeight : bounds.Height;
        var container = _rustPickerContainer ??= Window.Current.Compositor.CreateContainerVisual();
        if (!rust.SetCalendarPicker(container, (float)width, (float)height, PixelScale, stream.ToArray()))
        {
            CloseRustPicker();
            return;
        }
        ElementCompositionPreview.SetElementChildVisual(PickerOverlay, container);
        PickerPanel.Opacity = PickerScrim.Opacity = 0;
    }

    private void CloseRustPicker()
    {
        if (_rustPickerContainer is not { } container) return;
        if (_rust is { IsOpen: true } rust) rust.SetCalendarPicker(null, 0, 0, PixelScale, Array.Empty<byte>());
        ElementCompositionPreview.SetElementChildVisual(PickerOverlay, null);
        container.Dispose();
        _rustPickerContainer = null;
        PickerPanel.Opacity = PickerScrim.Opacity = 1;
    }
}
#endif
