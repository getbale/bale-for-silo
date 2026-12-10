/* seekref: the wrapper's seek calls against the libavformat it is built with, for the wrapper-shaped seek
 * references (<f>.seek3.tsv, written by refs.sh). Bale's own test tool; links FFmpeg, contains none of it.
 *   seekref <file> <n> <cur:target>...   seconds after the video stream's start time
 * Per case: a fresh open, avformat_seek_file(video stream, min, ts, max, 0) in its time base as the wrapper
 * calls it (forward: min = cur + (ts - cur) / 5, max = INT64_MAX; backward: min = INT64_MIN, max = ts), then
 * the first n packets, one line each, tab-separated:
 *   cur target min ts max stream pts dts duration size key crc32 pos   ("-" for no timestamp)
 * A failed seek prints one line: cur target min ts max fail */
#include <libavformat/avformat.h>
#include <libavutil/crc.h>
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void ts(int64_t v) { if (v == AV_NOPTS_VALUE) printf("\t-"); else printf("\t%" PRId64, v); }

int main(int argc, char **argv) {
    if (argc < 4) return 1;
    const AVCRC *crc = av_crc_get_table(AV_CRC_32_IEEE_LE);
    for (int c = 3; c < argc; c++) {
        AVFormatContext *s = NULL;
        if (avformat_open_input(&s, argv[1], NULL, NULL) < 0 || avformat_find_stream_info(s, NULL) < 0) return 2;
        int v = 0;
        for (unsigned i = 0; i < s->nb_streams; i++)
            if (s->streams[i]->codecpar->codec_type == AVMEDIA_TYPE_VIDEO &&
                !(s->streams[i]->disposition & AV_DISPOSITION_ATTACHED_PIC)) { v = i; break; }
        AVStream *st = s->streams[v];
        int64_t start = st->start_time == AV_NOPTS_VALUE ? 0 : st->start_time;
        double cur_s = atof(argv[c]), tgt_s = atof(strchr(argv[c], ':') + 1);
        int64_t cur = start + llround(cur_s * st->time_base.den / st->time_base.num);
        int64_t t = start + llround(tgt_s * st->time_base.den / st->time_base.num);
        int64_t mn = INT64_MIN, mx = t;
        if (t > cur) { mn = cur + (t - cur) / 5; mx = INT64_MAX; }
        char *cs = argv[c];
        *strchr(cs, ':') = '\t';
        if (avformat_seek_file(s, v, mn, t, mx, 0) < 0) {
            printf("%s\t%" PRId64 "\t%" PRId64 "\t%" PRId64 "\tfail\n", cs, mn, t, mx);
        } else {
            AVPacket *p = av_packet_alloc();
            for (int n = atoi(argv[2]); n > 0 && av_read_frame(s, p) >= 0; n--) {
                printf("%s\t%" PRId64 "\t%" PRId64 "\t%" PRId64 "\t%d", cs, mn, t, mx, p->stream_index);
                ts(p->pts); ts(p->dts);
                printf("\t%" PRId64 "\t%d\t%d\t%08x\t%" PRId64 "\n", p->duration, p->size, !!(p->flags & AV_PKT_FLAG_KEY),
                       av_crc(crc, 0xFFFFFFFF, p->data, p->size) ^ 0xFFFFFFFF, p->pos);
                av_packet_unref(p);
            }
            av_packet_free(&p);
        }
        avformat_close_input(&s);
    }
    return 0;
}
