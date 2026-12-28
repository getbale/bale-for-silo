using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>Of what a screen reader is to read (native/bale-app/src/window/host.rs's <c>Holder</c>).</summary>
internal enum DrawnPart { Page, Bar, Layer }

/// <summary>
/// The one element that has XAML's focus for everything that Rust draws in the window: the page, the shell's bar with its menus, and
/// what is open over both. Narrator can't see Rust's visuals, so the element's peer stands for the one of the three that has the
/// focus, and lists what that one shows.
/// </summary>
public sealed partial class PagesElement : ContentControl
{
    private DrawnPart _reads;

    public PagesElement()
    {
        Page = new DrawnItems(() => IsReading(DrawnPart.Page));
        Bar = new BarItems(this, () => IsReading(DrawnPart.Bar));
        Layer = new DrawnItems(() => IsReading(DrawnPart.Layer));
    }

    internal DrawnItems Page { get; }

    internal BarItems Bar { get; }

    internal DrawnItems Layer { get; }

    /// <summary>Who has the keys and the focus of what is drawn.</summary>
    internal DrawnPart Reads
    {
        get => _reads;
        set
        {
            if (_reads == value) return;
            if (_reads == DrawnPart.Bar) Bar.Release();
            _reads = value;
            // As when focus went from one element to the next.
            if (HasFocus && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
                FrameworkElementAutomationPeer.FromElement(this)?.RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
        }
    }

    internal bool HasFocus => FocusState != FocusState.Unfocused;

    private bool IsReading(DrawnPart part) => HasFocus && _reads == part;

    protected override AutomationPeer OnCreateAutomationPeer() => new PartPeer(this);

    private sealed partial class PartPeer(PagesElement owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() =>
            owner.Reads == DrawnPart.Bar ? AutomationControlType.Group : AutomationControlType.List;

        // What the elements were called that each had one of the three.
        protected override string GetClassNameCore() => owner.Reads == DrawnPart.Bar ? "ShellFocusHost" : nameof(RustGridHost);

        protected override string GetNameCore() => owner.Reads switch
        {
            DrawnPart.Bar => "Top bar",
            DrawnPart.Layer => owner.Layer.Title,
            _ => owner.Page.Title,
        };

        protected override IList<AutomationPeer> GetChildrenCore() => owner.Reads switch
        {
            DrawnPart.Bar => owner.Bar.Children(),
            DrawnPart.Layer => owner.Layer.Children(),
            _ => owner.Page.Children(),
        };
    }
}
