#ifndef BALE_DTS_PROBE_H
#define BALE_DTS_PROBE_H

/* Debug DTS decoder probe in Bale's bale_gpu.dll (debug-server builds only; production DLLs do not export it).
   Asks Media Foundation for DTS audio decoder MFTs (MFTEnumEx per DTS subtype), lists every audio decoder and
   its input subtypes, and pushes the caller's raw DTS core frames (split on the 0x7FFE8001 sync word, one
   frame per sample) through each DTS decoder found. Writes a UTF-8 plain-text report (not NUL-terminated)
   and returns the bytes written; a longer report is cut at a character boundary. Blocks the calling thread,
   which must be an MTA thread and never the UI thread. Never fails: every failing call is a report line. */

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The DTS core sync word, big-endian. */
#define BALE_DTS_PROBE_SYNC 0x7FFE8001u

/* dts_core: raw DTS core stream, or NULL with len 0 to skip the decode step. */
uint32_t bale_gpu_dts_probe(const uint8_t* dts_core, uint32_t len, uint8_t* report, uint32_t report_capacity);

#ifdef __cplusplus
}
#endif

#endif
