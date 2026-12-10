/* Prints each audio stream's codecpar after avformat_find_stream_info, the reference of params.tsv (refs.sh). */
#include <libavformat/avformat.h>
#include <stdio.h>
int main(int argc, char** argv) {
    av_log_set_level(AV_LOG_QUIET);
    for (int f = 1; f < argc; f++) {
        AVFormatContext* s = NULL;
        if (avformat_open_input(&s, argv[f], NULL, NULL) < 0 || avformat_find_stream_info(s, NULL) < 0)
            return 1;
        for (unsigned i = 0; i < s->nb_streams; i++) {
            const AVCodecParameters* p = s->streams[i]->codecpar;
            if (p->codec_type != AVMEDIA_TYPE_AUDIO)
                continue;
            unsigned long long mask = p->ch_layout.order == AV_CHANNEL_ORDER_NATIVE ? p->ch_layout.u.mask : 0;
            printf("%s\t%u\t%s\t%d\t%d\t%d\t%llx\t%d\t%d\t%lld\t%d\n", argv[f], i, avcodec_get_name(p->codec_id),
                   p->profile, p->sample_rate, p->ch_layout.nb_channels, mask, p->bits_per_raw_sample,
                   p->bits_per_coded_sample, (long long)p->bit_rate, p->frame_size);
        }
        avformat_close_input(&s);
    }
    return 0;
}
