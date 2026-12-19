using System.Net;
using System.Net.Http.Headers;
using Bale.Core.Api.Models;

namespace Bale.Core.Tests;

internal static class PlaybackMediaTestSupport
{
    public static byte[] Data { get; } = Enumerable.Range(0, 3 * 1024 * 1024).Select(i => (byte)(i % 251)).ToArray();

    public static PlaybackPlan Plan(string? url = "/api/v2/stream/session/file.mp4") => new()
    {
        Stream = new StreamV3 { Url = url, MimeType = "video/mp4", Container = "mp4", Protocol = "http" },
        Source = new PlaybackSource { DurationSeconds = 1800 },
        Delivery = "original_http",
        Timeline = new TimelineV3 { SourceStartSeconds = 120, PlayerStartSeconds = 0, TimelineOffsetSeconds = 120 },
    };

    /// <summary>Answers media requests from <see cref="Data"/> with byte ranges, in memory.</summary>
    internal sealed class RangeHandler : HttpMessageHandler
    {
        private readonly List<HttpRequestMessage> _requests = [];
        private readonly List<MediaBody> _bodies = [];

        public IReadOnlyList<HttpRequestMessage> Requests => _requests;
        public IReadOnlyList<MediaBody> Bodies => _bodies;
        public Action<HttpResponseMessage, int>? ConfigureResponse { get; init; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            _requests.Add(request);
            var range = request.Headers.Range?.Ranges.Single();
            var start = checked((int)(range?.From ?? 0));
            var end = checked((int)(range?.To ?? (Data.Length - 1)));
            var body = new MediaBody(Data[start..(end + 1)]);
            _bodies.Add(body);
            var response = new HttpResponseMessage(range is null ? HttpStatusCode.OK : HttpStatusCode.PartialContent)
            {
                Content = new StreamContent(body), RequestMessage = request,
            };
            response.Content.Headers.ContentType = new MediaTypeHeaderValue("video/mp4");
            response.Content.Headers.ContentLength = end - start + 1;
            if (range is not null) response.Content.Headers.ContentRange = new ContentRangeHeaderValue(start, end, Data.Length);
            ConfigureResponse?.Invoke(response, _requests.Count);
            return Task.FromResult(response);
        }
    }

    internal sealed class MediaBody(byte[] data) : MemoryStream(data, writable: false)
    {
        public bool IsDisposed { get; private set; }

        protected override void Dispose(bool disposing)
        {
            IsDisposed = true;
            base.Dispose(disposing);
        }
    }
}
