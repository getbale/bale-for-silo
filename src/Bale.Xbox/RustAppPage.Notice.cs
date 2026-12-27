using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// A line about what went wrong (host.rs's <c>Notice</c>), such as an account that couldn't be opened. It lies in the gap over
/// Change account's rows, clear of both columns; Rust draws it, and the XAML text is there for Narrator, which reads it at once.
/// </summary>
public sealed partial class RustAppPage
{
    // Made when first shown.
    private TextBlock? _notice;
    private RustSurface? _drawnNotice;

    private void ShowNotice(string text)
    {
        if (_notice is null)
        {
            _notice = CreateNotice();
            Root.Children.Insert(Root.Children.IndexOf(Host) + 1, _notice);
        }
        _notice.Text = text;
        _notice.Visibility = Visibility.Visible;
        if (_rust is { IsOpen: true }) (_drawnNotice ??= new RustSurface(_notice)).Show();
    }

    private static TextBlock CreateNotice()
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        var line = new TextBlock
        {
            FontFamily = LayoutV2.Inter,
            Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.DestructiveOnDark)),
            HorizontalAlignment = HorizontalAlignment.Left,
            VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(layout.AccountsLeft, layout.AccountsTop - tokens.GapLarge, 0, 0),
            Width = tokens.ContentRight - layout.AccountsLeft,
            TextTrimming = TextTrimming.CharacterEllipsis,
            Visibility = Visibility.Collapsed,
        };
        LayoutV2.TextLine(line, tokens.Caption);
        AutomationProperties.SetLiveSetting(line, AutomationLiveSetting.Assertive);
        return line;
    }

    /// <summary>The page leaves the screen.</summary>
    private void LeaveNotice()
    {
        _drawnNotice?.Dispose();
        _drawnNotice = null;
        if (_notice is not null) _notice.Visibility = Visibility.Collapsed;
    }

#if DEBUG_SERVER
    /// <summary>The debug server's fault: the page hears that the host couldn't open another account. False: this isn't Change account.</summary>
    internal bool DebugFailAccountChange()
    {
        if (_entry is not { Kind: RustAppEntry.ChangeAccountKind, Servers: { } servers } entry) return false;
        entry.Page.TellAccountsChanged(servers.Snapshot, isDone: false);
        return true;
    }
#endif
}
