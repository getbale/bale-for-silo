using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private ContainerVisual? _rustPickerContainer;

    /// <summary>Rust paints the picker over the shell, in the picker overlay's coordinates; PickerHost owns focus and input.</summary>
    private void SendRustPicker()
    {
        if (_rust is not { IsOpen: true } rust || !IsPickerOpen || _pickerCells.Count == 0) return;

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
            json.WriteString("zone", _pickerZone switch { PickerZone.Title => "title", PickerZone.Cell => "cell", _ => "today" });
            json.WriteNumber("index", _pickerZone == PickerZone.Today ? 0 : _pickerIndex);
            json.WriteString("decade", PickerDecade());
            json.WriteString("today", CalendarLocale.Today(UiCulture));
            json.WriteStartArray("titles");
            foreach (var heading in _pickerTitles) json.WriteStringValue(TitleLabel(heading));
            json.WriteEndArray();
            json.WriteStartArray("weekdays");
            if (_pickerLevel == CalendarPickerLevel.Days)
                foreach (var day in _pickerCells.Take(CalendarDayViewState.StripCount))
                    json.WriteStringValue(CalendarLocale.Weekday(day.Date, UiCulture));
            json.WriteEndArray();
            json.WriteStartArray("cells");
            for (int i = 0; i < _pickerCells.Count; i++)
            {
                var day = _pickerCells[i];
                json.WriteStartObject();
                json.WriteString("label", CellLabel(day));
                json.WriteNumber("opacity", day.Dim ? CalendarDayViewState.DimOpacity : 1);
                json.WriteBoolean("today", day.Today);
                json.WriteBoolean("origin", CalendarDayViewState.IsPickerOrigin(day.Date, _pickerOrigin, _pickerLevel));
                json.WriteBoolean("release", _pickerLevel == CalendarPickerLevel.Days && !day.Dim && PickerHasRelease(day.Date));
                json.WriteEndObject();
            }
            json.WriteEndArray();
            var ink = ReleaseInk();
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
            // Nothing would show the picker: close it and give focus back to the month button.
            Log.Info("Calendar: the Rust month picker did not open");
            ClosePicker(restore: true);
            return;
        }
        ElementCompositionPreview.SetElementChildVisual(PickerOverlay, container);
    }

    private void CloseRustPicker()
    {
        if (_rustPickerContainer is not { } container) return;
        if (_rust is { IsOpen: true } rust) rust.SetCalendarPicker(null, 0, 0, PixelScale, Array.Empty<byte>());
        ElementCompositionPreview.SetElementChildVisual(PickerOverlay, null);
        container.Dispose();
        _rustPickerContainer = null;
    }
}
