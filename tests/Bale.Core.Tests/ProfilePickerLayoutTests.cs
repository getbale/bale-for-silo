using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>Who's watching, Manage profiles and the PIN pad (ui-pages.md B.2 item 10). Source guards; not a UWP build or
/// render check. The numbers are ProfilesLayoutTests'.</summary>
public sealed class ProfilePickerLayoutTests
{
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
        var actions = Method(Source("ProfilesPage.RustV2.cs"), "private static PickerAction[] PickerActions(");
        Assert.Contains("managing ? [PickerAction.Done]", actions);
        Assert.Contains("canManage ? [PickerAction.Manage, PickerAction.ChangeAccount, PickerAction.SignOut]", actions);
        Assert.Contains(": [PickerAction.ChangeAccount, PickerAction.SignOut];", actions);
        Assert.Single(Picker.Descendants(), element => element.Name.LocalName == "ProfilePinDialog");
    }

    [Fact]
    public void ManagingShowsOnlyDoneAndHidesAdd()
    {
        var rebuild = Method(Source("ProfilesPage.Management.cs"), "private void RebuildProfiles(");
        Assert.Contains("if (canManage && !managing && CanAddProfile) views.Add(", rebuild);
        Assert.Contains("_actions = PickerActions(canManage, managing);", rebuild);
        Assert.Contains("TopBar.ShowBack = managing;", Method(Source("ProfilesPage.RustV2.cs"), "private void ShowHeading("));
    }

    [Fact]
    public void ASwitchStartsOnTheProfileThatWasOpen()
    {
        // The switch closes the profile first, so nothing saved names it any more (tvOS: defaultPickerFocus).
        Assert.Contains("Session.Client?.ProfileId ?? AppSettings.ProfileId ?? _household?.Opened;",
            Method(Source("ProfilesPage.Management.cs"), "private void RebuildProfiles("));
        Assert.Contains("Opened: closed?.ProfileId)",
            Method(Source(Path.Combine("Services", "Session.cs")), "private static void ShowProfilePicker("));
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
        Assert.DoesNotContain("_pickerShown", Method(page, "private void OpenPin("));
        Assert.DoesNotContain("_pickerShown", Method(page, "private void ClosePin("));
        var pad = Source(Path.Combine("Controls", "ProfilePinDialog.cs"));
        // The Rust keypad takes focus (its 5 first, native/bale-ui Keypad) once the pad has a size.
        Assert.Contains("FocusRetry.Until(this, () => !IsOpen || !RustShown || (host.Focus(FocusState.Programmatic)", pad);
        Assert.Contains("else _waitingForSize = true;", pad);
        // The keyboard's Backspace deletes a digit; it never cancels.
        var keys = Method(pad, "private void OnPinPreviewKeyDown(");
        Assert.True(keys.IndexOf("DeleteDigit();", StringComparison.Ordinal) > keys.IndexOf("args.Key == VirtualKey.Back", StringComparison.Ordinal));
    }
}
