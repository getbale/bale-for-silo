using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Auth;

/// <summary>An open pairing request: show <see cref="DisplayCode"/> and <see cref="ActivateText"/> on screen.</summary>
public sealed record DeviceLoginTicket(
    string DeviceCode,
    string UserCode,
    string VerificationUri,
    string VerificationUriComplete,
    DateTimeOffset ExpiresAt,
    TimeSpan Interval)
{
    public string DisplayCode => DeviceCodeFormat.Display(UserCode);

    public string ActivateText => DeviceCodeFormat.ActivateText(VerificationUri, VerificationUriComplete);

    /// <summary>Not its members, as a record does: whoever has the device code can collect the login.</summary>
    public override string ToString() => nameof(DeviceLoginTicket);
}

/// <summary>What the server can do with a code (native/bale-core/src/account_calls/device.rs).</summary>
/// <param name="Cancel">A code can be withdrawn.</param>
/// <param name="OpenedSignal">The server says when somebody opened the code's link.</param>
public sealed record DeviceLoginCapability(DeviceLoginState? State, bool? Cancel, bool? OpenedSignal);

[JsonConverter(typeof(JsonStringEnumConverter<DeviceLoginState>))]
public enum DeviceLoginState
{
    Available,
    Disabled,
    [JsonStringEnumMemberName("not_configured")] NotConfigured,
    Unsupported,
}

public enum DeviceLoginOutcome
{
    Approved,
    Denied,
    Expired,
    Canceled,
}

/// <summary>
/// How a pairing request ended. <see cref="Tokens"/> is set only when approved; <see cref="ProfileId"/> is the
/// profile the approver was using, when the server reports one.
/// </summary>
public sealed record DeviceLoginResult(DeviceLoginOutcome Outcome, TokenPair? Tokens = null, string? ProfileId = null, string? ProfileToken = null)
{
    /// <summary>Not the login's members, as a record does.</summary>
    public override string ToString() => $"{nameof(DeviceLoginResult)} {Outcome}";
}

/// <summary>
/// Signs a TV in without typing a password: the TV shows a code, the user approves it
/// from a signed-in phone or browser, and the TV collects tokens by polling.
/// </summary>
public sealed class DeviceLoginFlow
{
    private static readonly TimeSpan DefaultInterval = TimeSpan.FromSeconds(5);

    private readonly BaleCoreApi _server;
    private readonly TimeProvider _time;
    private readonly Func<TimeSpan, CancellationToken, Task> _delay;

    /// <param name="server">The server without a login.</param>
    internal DeviceLoginFlow(BaleCoreApi server, TimeProvider? time = null, Func<TimeSpan, CancellationToken, Task>? delay = null)
    {
        _server = server;
        _time = time ?? TimeProvider.System;
        _delay = delay ?? Task.Delay;
    }

    /// <summary>Whether the server has device sign-in turned on, and which extras it supports.</summary>
    public async Task<DeviceLoginCapability?> GetCapabilityAsync(CancellationToken cancellationToken = default) =>
        await _server.CallAsync("device.capability", BaleCoreApiJson.Default.DeviceLoginCapability, cancellationToken).ConfigureAwait(false);

    public async Task<DeviceLoginTicket> StartAsync(string deviceName, string devicePlatform, CancellationToken cancellationToken = default)
    {
        var start = await _server.CallAsync("device.start", BaleCoreApiJson.Default.DeviceLoginCode, cancellationToken, arguments =>
        {
            arguments.WriteString("name", deviceName);
            arguments.WriteString("platform", devicePlatform);
        }).ConfigureAwait(false) ?? throw new InvalidOperationException("The server returned an empty device login response.");

        return new DeviceLoginTicket(
            start.DeviceCode ?? throw new InvalidOperationException("The server did not return a device code."),
            start.UserCode ?? string.Empty,
            start.VerificationUri ?? string.Empty,
            start.VerificationUriComplete ?? string.Empty,
            Time(start.ExpiresAt) ?? _time.GetUtcNow().AddSeconds(start.ExpiresIn ?? 600),
            Seconds(start.Interval) ?? DefaultInterval);
    }

    /// <summary>
    /// Polls until the request is approved, denied or expires. <paramref name="onOpened"/> fires
    /// when the approver opens the link, so the TV can say "Approve on your phone".
    /// </summary>
    public async Task<DeviceLoginResult> WaitForApprovalAsync(
        DeviceLoginTicket ticket,
        Action? onOpened = null,
        CancellationToken cancellationToken = default)
    {
        var interval = ticket.Interval;
        var openedReported = false;

        while (true)
        {
            await _delay(interval, cancellationToken).ConfigureAwait(false);
            if (_time.GetUtcNow() >= ticket.ExpiresAt)
            {
                return new DeviceLoginResult(DeviceLoginOutcome.Expired);
            }

            DeviceLoginPoll? poll;
            try
            {
                poll = await _server.CallAsync("device.poll", BaleCoreApiJson.Default.DeviceLoginPoll, cancellationToken,
                    arguments => arguments.WriteString("code", ticket.DeviceCode)).ConfigureAwait(false);
            }
            catch (ApiException e) when (e.ResponseStatusCode == 404)
            {
                // The pairing row is gone: it expired server-side.
                return new DeviceLoginResult(DeviceLoginOutcome.Expired);
            }

            if (poll is null)
            {
                continue;
            }

            if (poll.Opened == true && !openedReported)
            {
                openedReported = true;
                onOpened?.Invoke();
            }

            switch (poll.Status)
            {
                case DeviceLoginStatus.Approved when poll.Tokens is not null:
                    return new DeviceLoginResult(DeviceLoginOutcome.Approved, poll.Tokens, NullIfEmpty(poll.ProfileId), NullIfEmpty(poll.ProfileToken));
                case DeviceLoginStatus.Denied:
                    return new DeviceLoginResult(DeviceLoginOutcome.Denied);
                case DeviceLoginStatus.Canceled:
                    return new DeviceLoginResult(DeviceLoginOutcome.Canceled);
                case DeviceLoginStatus.Expired:
                case DeviceLoginStatus.Consumed:
                    return new DeviceLoginResult(DeviceLoginOutcome.Expired);
            }

            interval = Seconds(poll.PollAfter) ?? interval;
        }
    }

    /// <summary>Withdraws the request so an abandoned code can't be approved later. Best effort.</summary>
    public async Task CancelAsync(DeviceLoginTicket ticket, CancellationToken cancellationToken = default)
    {
        try
        {
            await _server.RunAsync("device.cancel", cancellationToken, arguments => arguments.WriteString("code", ticket.DeviceCode)).ConfigureAwait(false);
        }
        catch (ApiException)
        {
            // Older servers lack cancel; the code will simply expire.
        }
    }

    private static string? NullIfEmpty(string? value) => string.IsNullOrEmpty(value) ? null : value;

    private static TimeSpan? Seconds(long? value) => value is > 0 ? TimeSpan.FromSeconds(value.Value) : null;

    /// <summary>As the generated client reads a time: null for a text that is none.</summary>
    private static DateTimeOffset? Time(JsonElement? value) => value is not { ValueKind: JsonValueKind.String } text ? null
        : text.TryGetDateTimeOffset(out var time)
            || DateTimeOffset.TryParse(text.GetString(), CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out time) ? time : null;
}

/// <summary>The call <c>device.start</c> (account_calls/device.rs). A class and not a record, because a record's text shows its members.</summary>
internal sealed class DeviceLoginCode
{
    public string? DeviceCode { get; init; }
    public string? UserCode { get; init; }
    public string? VerificationUri { get; init; }
    public string? VerificationUriComplete { get; init; }
    /// <summary>The server's own text.</summary>
    public JsonElement? ExpiresAt { get; init; }
    public long? ExpiresIn { get; init; }
    public long? Interval { get; init; }
}

/// <summary>The call <c>device.poll</c>: what became of a code. A class for the same reason.</summary>
internal sealed class DeviceLoginPoll
{
    public DeviceLoginStatus? Status { get; init; }
    public bool? Opened { get; init; }
    /// <summary>Seconds until the server may be asked again.</summary>
    public long? PollAfter { get; init; }
    public string? ProfileId { get; init; }
    public string? ProfileToken { get; init; }
    public TokenPair? Tokens { get; init; }
}

[JsonConverter(typeof(JsonStringEnumConverter<DeviceLoginStatus>))]
internal enum DeviceLoginStatus { Pending, Approved, Denied, Consumed, Canceled, Expired }
