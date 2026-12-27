namespace Bale.Core.Tests;

/// <summary>
/// The app's side of Who's watching, a profile's form and its pictures (ui-pages.md B.2 item 10), which only the console can run:
/// these read its source. The pages are tested in native/bale-app/src/profiles_page/tests, profile_editor_page/tests and
/// profile_picture_page/tests, the household in native/bale-core/src/household/tests.
/// </summary>
public sealed class ProfilePagesWiringTests
{
    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));

    private static string Method(string source, string signature)
    {
        var start = source.IndexOf(signature, StringComparison.Ordinal);
        Assert.True(start >= 0, signature);
        return source[start..source.IndexOf("\n    }", start, StringComparison.Ordinal)];
    }

    private static void InOrder(string source, params string[] parts)
    {
        var from = 0;
        foreach (var part in parts)
        {
            var at = source.IndexOf(part, from, StringComparison.Ordinal);
            Assert.True(at >= 0, part);
            from = at + part.Length;
        }
    }

    [Fact]
    public void ASwitchStartsOnTheProfileThatWasOpen()
    {
        // The switch closes the profile first, so nothing saved names it any more (tvOS: defaultPickerFocus).
        Assert.Contains("entry.Client.ProfileId ?? AppSettings.ProfileId ?? entry.Opened", Read("RustAppPage.Profiles.cs"));
        Assert.Contains("RustAppEntry.Profiles(client, add, closed?.ProfileId)",
            Method(Read("Services/Session.cs"), "private static void ShowProfilePicker("));
    }

    [Fact]
    public void BackAnswersWhatIsOpenBeforeThePageHearsOfIt()
    {
        var page = Read("RustAppPage.xaml.cs");
        InOrder(Method(page, "public bool OnBack()"), "DismissProfilePrompt()", "if (_rust is null && ShowsProfiles", "LeaveProfiles(entry);",
            "_rust.Key(VirtualKey.Escape");
        InOrder(Method(Read("RustAppPage.Profiles.cs"), "private void LeaveProfiles("), "DebugServer.CloseAuthPreview(Frame)",
            "Session.TryCancelProfileSwitch(Frame)", "AskToLeave();", "TellStays();");
    }

    /// <summary>Leaving the offer is "Ask every time".</summary>
    [Fact]
    public void TheOfferHasFocusOnItsYes()
    {
        var offer = Method(Read("RustAppPage.Profiles.cs"), "private void ShowOffer(");
        InOrder(offer, "_offer.SecondaryClicked += () => _entry?.Page.Tell(\"confirmed\");", "_offer.Dismissed += () => _entry?.Page.Tell(\"dismissed\");",
            "primaryLabel: Text(request, \"decline\")!", "secondaryLabel: Text(request, \"accept\"), initialFocus: SkylineModalDialogAction.Secondary");
    }

    [Fact]
    public void OnlyTheFormAndChangeAccountLeadBackToTheProfileThatASwitchClosed() =>
        InOrder(Method(Read("RustAppPage.Profiles.cs"), "private void OnNavigatedFromProfiles("),
            "e.Parameter is RustAppEntry { Kind: RustAppEntry.ChangeAccountKind or RustAppEntry.ProfileEditorKind };",
            "if (ShowsProfiles && !IsProfilePreview && !comesBack) Session.ForgetProfileSwitchReturn();");

    /// <summary>Nothing of a made-up household reaches the signed-in viewer: the page doesn't ask for it, and the host doesn't do it.</summary>
    [Fact]
    public void APreviewChangesNothingOfTheSignedInViewer()
    {
        var requests = Method(Read("RustAppPage.Profiles.cs"), "private void OnProfileRequest(");
        InOrder(requests, "case var _ when entry.IsPreview:", "case \"profile_count\":", "case \"read_account\":", "case \"save_setting\"",
            "case \"open_profile\":", "case \"profile_saved\":", "case \"profile_deleted\":", "case \"change_account\":", "case \"sign_out\":");
    }

    [Fact]
    public void ADeletedProfileIsForgotten()
    {
        var forget = Method(Read("RustAppPage.Profiles.cs"), "private static void ForgetDeletedProfile(");
        InOrder(forget, "if (entry.Client.ProfileId == id)", "entry.Client.UseProfile(null);", "Session.ProfileName = null;",
            "if (AppSettings.ProfileId == id)", "AppSettings.ProfileId = null;", "Session.Persist();");
    }

    [Fact]
    public void ThePinPadTakesFocusOnceItHasASize()
    {
        var pad = Read("Controls/ProfilePinDialog.cs");
        // The Rust keypad takes focus (its 5 first, native/bale-ui Keypad).
        Assert.Contains("FocusRetry.Until(this, () => !IsOpen || !RustShown || (host.Focus(FocusState.Programmatic)", pad);
        Assert.Contains("else _waitingForSize = true;", pad);
        // The keyboard's Backspace deletes a digit; it never cancels.
        InOrder(Method(pad, "private void OnPinPreviewKeyDown("), "args.Key == VirtualKey.Back", "DeleteDigit();");
    }

    /// <summary>What Rust knows of the profiles, and who manages them, is one account's.</summary>
    [Fact]
    public void AnotherAccountOrNoneForgetsTheHousehold()
    {
        var client = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "SiloClient.cs.txt"));
        foreach (var signature in new[] { "public void RestoreSession(", "public void SignIn(", "public void ForgetSession()" })
            InOrder(Method(client, signature), "Interlocked.Increment(ref _accountGeneration);", "_native.ForgetHousehold();");
        InOrder(Method(client, "public void Dispose()"), "_native.ForgetHousehold();", "_native.Dispose();");
        Assert.Equal(3, client.Split("Interlocked.Increment(ref _accountGeneration);").Length - 1);
    }

    /// <summary>Its digits are for the page alone.</summary>
    [Fact]
    public void ThePinIsNeverLogged()
    {
        Assert.DoesNotContain("Log.", Method(Read("RustAppPage.Profiles.cs"), "private void AskPin("));
        Assert.DoesNotContain("Log.", Method(Read("RustAppPage.Profiles.cs"), "private void OpenProfile("));
    }

    [Fact]
    public void DebugRoutesRemainDevelopmentOnlyAndUseAnExplicitDisposableHousehold()
    {
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "DebugServer.cs.txt"));
        Assert.StartsWith("#if DEBUG_SERVER", source);
        foreach (var route in new[] { "profiles/manage", "profile/create", "profile/edit", "profile/picture", "profile/pin" })
            Assert.Contains($"case (\"POST\", \"/show/{route}\"):", source);
        var profileBranch = source[source.IndexOf("        if (path is \"/show/profiles/manage\"", StringComparison.Ordinal)
            ..source.IndexOf("        // Only disposable fixtures:", StringComparison.Ordinal)];
        InOrder(profileBranch, "RustAppEntry.ProfilesPreview(", "frame.Navigate(typeof(RustAppPage), profiles)", "RustAppEntry.ProfileEditor(profiles, edited)",
            "RustAppEntry.ProfilePicture(editor, edited)");
        Assert.DoesNotContain("Session.", profileBranch);
        Assert.DoesNotContain("AppSettings.", profileBranch);
        Assert.Contains("while (frame.Content is RustAppPage { IsProfilePreview: true }", source);
        Assert.Contains("if (frame.Content is RustAppPage { IsProfilePreview: true }) break;", source);
        var preview = Method(Read("Views/RustAppEntry.cs"), "internal static RustAppEntry ProfilesPreview(");
        Assert.Contains("CreateProfilesPage(sample: true", preview);
        Assert.Contains("IsPreview = true, OwnsClient = true", preview);
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        foreach (var route in new[] { "profiles manage", "profile create", "profile edit", "profile picture", "profile pin" })
            Assert.Contains($"\"{route}\") route={route.Replace(' ', '/')} ;;", script);
    }
}
