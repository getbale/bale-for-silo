using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox.Controls;

/// <summary>One native/AOT-safe card menu shared by every card surface; no runtime XAML or resource lookup.</summary>
public sealed partial class CardActionMenu : UserControl
{
    private readonly DispatcherTimer _statusTimer = new() { Interval = TimeSpan.FromSeconds(5) };
    private OverlayMenuPanel? _activeV2Menu;
    private RustSurface? _rustStatus;

#if DEBUG_SERVER
    internal static CardActionMenu? ActiveStatus { get; private set; }

    internal string DebugRustStatus => RustSurface.DebugLine("card_status", _rustStatus, StatusText.Text);
#endif

    public CardActionMenu()
    {
        InitializeComponent();
        _statusTimer.Tick += (_, _) => ClearStatus();
        Unloaded += (_, _) => ClearStatus();
    }

    public event Action<CardAction>? Chosen;
    public event Action? Dismissed;
    public bool IsOpen => _activeV2Menu?.IsOpen == true;
    internal Control? FocusTarget => _activeV2Menu?.FocusTarget;

    internal void Show(IReadOnlyList<CardMenuEntry> entries, ContentControl origin, OverlayMenuPanel? shellPanel, bool useRust = false) =>
        Show(entries, menu => CardAnchor(menu, origin), shellPanel, useRust);

    /// <summary>Opens on a card that is no XAML control (a Rust page's): <paramref name="anchor"/> gives the top edge
    /// of its art in the menu's coordinates.</summary>
    internal void Show(IReadOnlyList<CardMenuEntry> entries, Func<UIElement, Rect> anchor, OverlayMenuPanel? shellPanel, bool useRust = false)
    {
        ClearStatus();
        var menu = shellPanel ?? V2Menu;
        _activeV2Menu = menu;
        menu.UseRust = useRust;
        menu.Dismissed += OnV2Dismissed;
        IsHitTestVisible = shellPanel is null;
        menu.Show(null, entries.Select(entry => new OverlayMenuRow(entry.Label, () => Chosen?.Invoke(entry.Action))).ToArray(),
            () => anchor(menu), cardAnchor: true);
    }

    public void Hide() => Hide(null);

    internal void Hide(Control? rustReturnFocus)
    {
        if (_activeV2Menu is { } menu)
        {
            _activeV2Menu = null;
            menu.Dismissed -= OnV2Dismissed;
            menu.Hide(menu.RustShown ? rustReturnFocus : null);
            menu.UseRust = false;
        }
        IsHitTestVisible = false;
    }

    private void OnV2Dismissed() => Dismissed?.Invoke();

    public void ShowStatus(string message)
    {
        StatusText.Text = message;
        StatusPanel.Visibility = Visibility.Visible;
        if (RustUi.Current is { IsOpen: true })
            (_rustStatus ??= new RustSurface(StatusPanel)).Show();
#if DEBUG_SERVER
        ActiveStatus = this;
#endif
        _statusTimer.Stop();
        _statusTimer.Start();
    }

    public void ClearStatus()
    {
        _statusTimer.Stop();
        StatusPanel.Visibility = Visibility.Collapsed;
        _rustStatus?.Dispose();
#if DEBUG_SERVER
        if (ReferenceEquals(ActiveStatus, this)) ActiveStatus = null;
#endif
    }

    public void HandleNavigation(KeyRoutedEventArgs args)
    {
        if (_activeV2Menu is { IsOpen: true } menu) menu.HandleNavigation(args);
    }

    internal XamlFocusRouter.Binding RouterZone() => _activeV2Menu!.RouterZone("card-menu");

    private static Rect CardAnchor(UIElement overlay, ContentControl origin)
    {
        // Use the resting artwork slot, independent of focus scale and caption.
        if (origin.ContentTemplateRoot is FrameworkElement root && root.FindName("Art") is FrameworkElement art
            && VisualTreeHelper.GetParent(art) is UIElement parent)
        {
            var slot = LayoutInformation.GetLayoutSlot(art);
            return parent.TransformToVisual(overlay).TransformBounds(new Rect(slot.X + art.Margin.Left,
                slot.Y + art.Margin.Top, art.ActualWidth, 0));
        }

        return origin.TransformToVisual(overlay).TransformBounds(new Rect(0, 0, origin.ActualWidth, 0));
    }


}
