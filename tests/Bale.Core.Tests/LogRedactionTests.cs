using Bale.Core.Api.Models;
using Bale.Core.Text;

namespace Bale.Core.Tests;

/// <summary>
/// What the C# side gives the app's log. What Rust lets through is native/bale-core/src/app_log and log_redaction.rs's, with their tests.
/// </summary>
public sealed class LogRedactionTests
{
    [Fact]
    public void AnApiProblemKeepsItsStatusAndTitleAndItsDetailOnlyInDebugBuilds()
    {
        var problem = new Problem { ResponseStatusCode = 403, Title = "Forbidden", Detail = "Profile 7 of alex is locked" };
        Assert.Equal("HTTP 403 Forbidden ", LogRedaction.Describe(problem, includeDetail: false));
        Assert.Equal("HTTP 403 Forbidden: Profile 7 of alex is locked ", LogRedaction.Describe(problem, includeDetail: true));
        Assert.Equal("HTTP 500 ", LogRedaction.Describe(new ApiException("Failed.") { ResponseStatusCode = 500 }, includeDetail: true));
        Assert.Equal(string.Empty, LogRedaction.Describe(new InvalidOperationException("x"), includeDetail: true));
    }

    [Fact]
    public void TheAppLogsEveryLineThroughRust()
    {
        // Release builds (no DEBUG_SERVER) say no problem detail. Which redaction a build has: native/bale-native/src/app_log.rs.
        var release = Rav1gReleaseTests.Release("Log.cs.txt");
        Assert.Contains("private const bool DebugServerBuild = false;", release);
        Assert.DoesNotContain("problem.Detail", release);
        Assert.DoesNotContain("bale_app_log_lines", release);
        var debug = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Log.cs.txt"));
        Assert.Contains("private const bool DebugServerBuild = true;", debug);
        Assert.Contains("{LogRedaction.Describe(ex, includeDetail: DebugServerBuild)}{ex}", debug);
        Assert.DoesNotContain("File.", debug);
    }
}
