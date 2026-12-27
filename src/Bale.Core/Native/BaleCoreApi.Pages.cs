using System.Net.Http;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Connection;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>
/// The calls that pages and the session's memory make themselves (native/bale-core/src/login_source.rs). They run on Rust's own threads and ask here
/// for the login of the moment, and once more, with the bearer the server refused, to renew it.
/// </summary>
internal sealed partial class BaleCoreApi
{
    private bool _answersLogin;

    /// <param name="start"><see cref="AppPage.GridStart"/> or another page's.</param>
    public unsafe AppPage CreatePage(byte[] start)
    {
        AnswerLogins();
        ulong page;
        int status;
        fixed (byte* json = start) status = bale_app_create(_session, json, (nuint)start.Length, out page);
        return Made(status, page);
    }

    /// <summary>Makes a page for nobody yet: before a sign-in, and about the accounts themselves.</summary>
    public static unsafe AppPage CreatePageOfNobody(byte[] start)
    {
        ulong page;
        int status;
        fixed (byte* json = start) status = bale_app_create(0, json, (nuint)start.Length, out page);
        return Made(status, page);
    }

    private static AppPage Made(int status, ulong page) =>
        status == 0 ? new AppPage(page) : throw new BaleCoreException($"There is no page (0x{unchecked((uint)status):X8}).");

    /// <summary>From here on Rust's questions for the login come here.</summary>
    private unsafe void AnswerLogins()
    {
        if (_answersLogin) return;
        // Weak and never freed: a call under way outlives the client, and then finds nobody.
        var self = GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak));
        if (bale_core_api_set_login(_session, &OnLoginAsked, self) != 0) throw new BaleCoreException("The API session is closed.");
        _answersLogin = true;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static unsafe void OnLoginAsked(nint context, nint question, byte* rejected, nuint length)
    {
        var token = rejected is null ? null : Encoding.UTF8.GetString(rejected, checked((int)length));
        _ = AnswerLoginAsync(GCHandle.FromIntPtr(context).Target as BaleCoreApi, question, token);
    }

    private static async Task AnswerLoginAsync(BaleCoreApi? api, nint question, string? rejected) =>
        Answer(question, api is null ? NoLogin("other") : await api.LoginAsync(rejected).ConfigureAwait(false));

    /// <summary>The headers of a page's or a player's call, or why there are none, as Rust reads it.</summary>
    /// <param name="rejected">The bearer the server has just refused; null for a call's first try.</param>
    /// <param name="viewer">Whose call it is, when it is not the acting profile's.</param>
    internal async Task<byte[]> LoginAsync(string? rejected, ProfileRequestOption? viewer = null)
    {
        try
        {
            return NativeHeaderRefresh.Json(await _headers(viewer, rejected, _lifetime.Token).ConfigureAwait(false));
        }
        catch (Exception error) when (error is HttpRequestException or TimeoutException)
        {
            return NoLogin("network");
        }
        // Somebody else watches now.
        catch (OperationCanceledException) when (viewer is not null)
        {
            return NoLogin("stopped");
        }
        catch (ApiException error) when (viewer is not null)
        {
            return RefusedLogin(error);
        }
        catch (Exception)
        {
            return NoLogin("other");
        }
    }

    private static byte[] NoLogin(string why) => Encoding.UTF8.GetBytes($"\"{why}\"");

    /// <summary>The server's words about a renewal (login_source.rs's <c>RefusedRenewal</c>).</summary>
    private static byte[] RefusedLogin(ApiException error)
    {
        var problem = error as Problem;
        return Player.Json(json =>
        {
            json.WriteStartObject("refused");
            json.WriteNumber("status", error.ResponseStatusCode);
            json.WriteString("type", problem?.Type);
            json.WriteString("title", problem?.Title);
            json.WriteString("detail", problem?.Detail);
            json.WriteEndObject();
        });
    }

    private static unsafe void Answer(nint question, byte[] answer)
    {
        fixed (byte* json = answer) bale_core_api_login(question, json, (nuint)answer.Length);
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_api_set_login(SessionHandle session, delegate* unmanaged[Cdecl]<nint, nint, byte*, nuint, void> ask, nint context);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe void bale_core_api_login(nint question, byte* json, nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_create(SessionHandle session, byte* json, nuint length, out ulong page);

    /// <param name="noSession">0.</param>
    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_create(nint noSession, byte* json, nuint length, out ulong page);
}
