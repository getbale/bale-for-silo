using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>Who's watching, Manage profiles and the PIN pad (ui-pages.md B.2 item 10). Source guards; not a UWP build or
/// render check. The numbers are ProfilesLayoutTests'.</summary>
public sealed class ProfilePickerLayoutTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static XElement Named(XDocument document, string name) => document.Descendants()
        .Single(element => (string?)element.Attribute(Xaml + "Name") == name);
    private static XDocument Picker => XDocument.Load(Path.Combine(AppContext.BaseDirectory, "ProfilesPage.xaml"));
    private static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
    private static string Method(string source, string signature)
    {
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        return source[start..source.IndexOf("\n    }", start, StringComparison.Ordinal)];
    }

    [Fact]
    public void ManagePrecedesTheOtherButtonsAndReusesThePickerPinPrompt()
    {
        var picker = Picker;
        var actions = Named(picker, "PickerActions").Elements(Ui + "Button");
        Assert.Equal(["ManageButton", "ChangeAccountButton", "SignOutButton", "DoneButton"], actions.Select(button => (string?)button.Attribute(Xaml + "Name")));
        Assert.Equal("Collapsed", (string?)Named(picker, "ManageButton").Attribute("Visibility"));
        Assert.Equal("Collapsed", (string?)Named(picker, "DoneButton").Attribute("Visibility"));
        Assert.Single(picker.Descendants(), element => element.Name.LocalName == "ProfilePinDialog");
        // Translated buttons wrap instead of being cut off.
        Assert.Equal("FlowRow", Named(picker, "PickerActions").Name.LocalName);
    }

    [Fact]
    public void ManagingShowsOnlyDoneAndHidesAdd()
    {
        var rebuild = Method(Source("ProfilesPage.Management.cs"), "private void RebuildProfiles(");
        Assert.Contains("if (canManage && !managing && CanAddProfile) views.Add(", rebuild);
        Assert.Contains("ManageButton.Visibility = canManage && !managing ?", rebuild);
        Assert.Contains("ChangeAccountButton.Visibility = SignOutButton.Visibility = managing ?", rebuild);
        Assert.Contains("DoneButton.Visibility = managing ?", rebuild);
        Assert.Contains("TopBar.ShowBack = managing;", Method(Source("ProfilesPage.LayoutV2.cs"), "private void ShowHeading("));
    }

    [Fact]
    public void BackAnswersAnOpenPromptThenFinishesManagingBeforeItLeaves()
    {
        var back = Method(Source("ProfilesPage.xaml.cs"), "public bool OnBack()");
        var order = new[] { "RememberPrompt.Dismiss()", "ClosePin();", "FinishManaging();", "DebugServer.CloseAuthPreview(Frame)", "Session.TryCancelProfileSwitch(Frame)", "LeavePromptHost.Show();" }
            .Select(text => back.IndexOf(text, StringComparison.Ordinal)).ToArray();
        Assert.DoesNotContain(-1, order);
        Assert.Equal(order.Order(), order);
        // Dismissing the offer is "Ask every time".
        Assert.Contains("RememberPrompt.Dismissed += () => AnswerRememberOffer(remember: false);", Source("ProfilesPage.xaml.cs"));
    }

    [Fact]
    public void LeavingThePickerEndsManagingExceptForTheEditor() =>
        Assert.Contains("if (e.SourcePageType != typeof(ProfileEditorPage)) _gate?.Done();", Source("ProfilesPage.xaml.cs"));

    [Fact]
    public void ThePickerStaysUpBehindThePinPad()
    {
        var page = Source("ProfilesPage.xaml.cs");
        Assert.DoesNotContain("PickerPanel", Method(page, "private void OpenPin("));
        Assert.DoesNotContain("PickerPanel", Method(page, "private void ClosePin("));
        var pad = Source(Path.Combine("Controls", "ProfilePinDialog.xaml.cs"));
        Assert.Contains("FocusRetry.Until(this, () => !IsOpen || _five.Focus(FocusState.Programmatic));", pad);
        Assert.Contains("if (digit == 5) _five = key;", pad);
        // The keyboard's Backspace deletes a digit; it never cancels.
        var keys = Method(pad, "private void OnPinPreviewKeyDown(");
        Assert.True(keys.IndexOf("DeleteDigit();", StringComparison.Ordinal) > keys.IndexOf("args.Key == VirtualKey.Back", StringComparison.Ordinal));
    }

    [Fact]
    public void NothingOnThePickerScales()
    {
        Assert.DoesNotContain("Scale", Source("ProfilesPage.LayoutV2.cs"));
        Assert.DoesNotContain("Scale", Source("ProfilesPage.xaml.cs"));
    }
}
