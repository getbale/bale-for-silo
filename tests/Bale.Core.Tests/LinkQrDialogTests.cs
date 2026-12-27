namespace Bale.Core.Tests;

/// <summary>The dialog of a link of Settings (Controls/LinkQrDialog), over the shared modal dialog.</summary>
public class LinkQrDialogTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }

    [Fact]
    public void ALinkGivesFocusBackBeforeItHides()
    {
        Assert.Contains("Dialog.Dismissing += () => Dismissing?.Invoke();", Read("LinkQrDialog.cs.txt"));

        var dialog = Read("SkylineModalDialog.cs.txt");
        InOrder(Section(dialog, "public bool Dismiss()", "private static bool IsBackKey("),
            "if (Dismissing is { } restoreFocus)", "DetachFocusBoundary();", "restoreFocus();", "Hide();");
        Assert.Contains("if (_backPressed) Dismiss();", dialog);
        Assert.Contains("Dismiss();", Section(dialog, "case SkylineModalDialogAction.Primary when _primaryDismisses:", "case SkylineModalDialogAction.Primary:"));
    }
}
