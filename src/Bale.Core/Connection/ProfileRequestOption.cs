using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>Whom a request is for, when it is not whoever acts when it is sent (native/bale-core/src/sign_in/viewer.rs's <c>ActingAs</c>).</summary>
internal sealed class ProfileRequestOption
{
    private readonly LoginViewer? _viewer;
    private readonly Func<bool>? _isCurrent;

    private ProfileRequestOption(LoginViewer? viewer, Func<bool>? isCurrent) => (_viewer, _isCurrent) = (viewer, isCurrent);

    /// <summary>
    /// APIv2Client.swift householdProfileList (Apple b5c73e3a): name no profile, so a deleted active profile cannot
    /// turn the read into a 404, but keep the session's PIN proof on the request as Apple does.
    /// </summary>
    public static ProfileRequestOption AccountKeepingProof() => new(null, null);

    /// <summary>For this viewer only: it isn't sent, and its answer doesn't count, once somebody else acts.</summary>
    public static ProfileRequestOption Of(LoginViewer viewer, Func<bool> isCurrent) => new(viewer, isCurrent);

    public LoginViewer Viewer => _viewer ?? throw new InvalidOperationException("The request is for no viewer.");

    public bool IsCurrent => _isCurrent?.Invoke() != false;

    public void CheckCurrent()
    {
        if (!IsCurrent) throw new OperationCanceledException("The profile management account changed.");
    }

    public void Write(Utf8JsonWriter json)
    {
        if (_viewer is not { } viewer)
        {
            json.WriteStringValue("household");
            return;
        }
        json.WriteStartObject();
        viewer.Write(json, "viewer");
        json.WriteEndObject();
    }
}
