using Bale.Core.Connection;

namespace Bale.Xbox.Services;

#if DEBUG_SERVER
/// <summary>The debug server's sign-in previews (disposable fixtures, no network or storage): which screen to show.</summary>
internal enum ConnectionScreen { Server, Login, Expired, Password, HttpWarning, Discovery }
internal sealed record ConnectionNavigation(ConnectionPreview Preview, ConnectionScreen Screen = ConnectionScreen.Server);
#endif
