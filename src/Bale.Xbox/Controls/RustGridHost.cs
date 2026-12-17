using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Automation.Provider;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// The element a Rust grid page (RustGridPage) draws in. Narrator can't see Rust's visuals, so this element's peer is a
/// list of item peers named like the XAML cards, and the card Rust focuses raises focus-changed.
/// </summary>
public sealed partial class RustGridHost : ContentControl
{
    private readonly List<string> _names = [];
    private readonly Dictionary<int, ItemPeer> _peers = [];
    private ItemPeer? _other;
    private FieldPeer? _field;

    /// <summary>The text field Rust draws that has focus (RustTextFields), or null.</summary>
    internal FieldPeer? Field => _field;

    internal string Title { get; set; } = string.Empty;

    /// <summary>The card focused, or -1 when focus is on something else of the page (Retry).</summary>
    internal int Focused { get; private set; } = -1;

    /// <summary>What Rust's focus is called (debug `where`).</summary>
    internal string FocusedName { get; private set; } = string.Empty;

    internal void SetItems(IEnumerable<string> names, bool append)
    {
        if (!append) Clear();
        _names.AddRange(names);
    }

    internal void Clear()
    {
        _names.Clear();
        _peers.Clear();
        _other = null;
        Focused = -1;
    }

    /// <summary>Rust moved its focus to card <paramref name="index"/> (or to something else, -1) named <paramref name="name"/>.</summary>
    internal void FocusChanged(int index, string name)
    {
        Focused = index;
        FocusedName = name;
        AutomationPeer peer;
        if (index >= 0 && index < _names.Count)
        {
            _names[index] = name;
            peer = Peer(index);
        }
        else
        {
            peer = _other ??= new ItemPeer(this, -1);
            _other.Name = name;
        }
        if (FocusState != Windows.UI.Xaml.FocusState.Unfocused
            && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            peer.RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
    }

    /// <summary>
    /// Focus is on a text field Rust draws: Narrator hears an edit box named <paramref name="name"/> holding
    /// <paramref name="value"/> (a password's is never given). <paramref name="setValue"/> takes a screen reader's text.
    /// </summary>
    internal void FieldFocused(string name, string value, bool password, Action<string>? setValue)
    {
        var field = _field ??= new FieldPeer(this);
        var moved = Focused != -2 || field.Name != name;
        Focused = -2;
        FocusedName = name;
        field.Name = name;
        field.Password = password;
        field.SetValueAction = setValue;
        var before = field.Value;
        field.Value = password ? string.Empty : value;
        if (FocusState == Windows.UI.Xaml.FocusState.Unfocused) return;
        if (moved && AutomationPeer.ListenerExists(AutomationEvents.AutomationFocusChanged))
            field.RaiseAutomationEvent(AutomationEvents.AutomationFocusChanged);
        else if (!password && before != field.Value && AutomationPeer.ListenerExists(AutomationEvents.PropertyChanged))
            field.RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, before, field.Value);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new ListPeer(this);

    private ItemPeer Peer(int index)
    {
        if (!_peers.TryGetValue(index, out var peer)) _peers[index] = peer = new ItemPeer(this, index);
        peer.Name = _names[index];
        return peer;
    }

    private sealed partial class ListPeer(RustGridHost owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.List;

        protected override string GetClassNameCore() => nameof(RustGridHost);

        protected override string GetNameCore() => owner.Title;

        protected override IList<AutomationPeer> GetChildrenCore()
        {
            var children = new List<AutomationPeer>(owner._names.Count + 1);
            for (var i = 0; i < owner._names.Count; i++) children.Add(owner.Peer(i));
            if (owner.Focused == -2 && owner._field is { } field) children.Add(field);
            else if (owner.Focused < 0 && owner._other is { } other) children.Add(other);
            return children;
        }
    }

    /// <summary>A text field Rust draws: an edit box with a value, as the XAML TextBox and PasswordBox were.</summary>
    internal sealed partial class FieldPeer(RustGridHost owner) : AutomationPeer, IValueProvider
    {
        internal string Name { get; set; } = string.Empty;
        internal bool Password { get; set; }
        internal Action<string>? SetValueAction { get; set; }

        public string Value { get; internal set; } = string.Empty;

        public bool IsReadOnly => SetValueAction is null;

        public void SetValue(string value) => SetValueAction?.Invoke(value);

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.Value ? this : base.GetPatternCore(patternInterface);

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Edit;

        protected override string GetClassNameCore() => Password ? "PasswordBox" : "TextBox";

        protected override string GetNameCore() => Name;

        protected override bool IsPasswordCore() => Password;

        protected override bool HasKeyboardFocusCore() =>
            owner.FocusState != Windows.UI.Xaml.FocusState.Unfocused && owner.Focused == -2;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }

    private sealed partial class ItemPeer(RustGridHost owner, int index) : AutomationPeer
    {
        internal string Name { get; set; } = string.Empty;

        protected override AutomationControlType GetAutomationControlTypeCore() =>
            index < 0 ? AutomationControlType.Button : AutomationControlType.ListItem;

        protected override string GetClassNameCore() => index < 0 ? "RustGridButton" : "RustGridCard";

        protected override string GetNameCore() => Name;

        protected override bool HasKeyboardFocusCore() =>
            owner.FocusState != Windows.UI.Xaml.FocusState.Unfocused && owner.Focused == index;

        protected override bool IsKeyboardFocusableCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override bool IsControlElementCore() => true;

        protected override bool IsEnabledCore() => true;

        protected override bool IsOffscreenCore() => false;
    }
}
