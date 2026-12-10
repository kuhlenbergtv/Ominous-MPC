/* Ominous MPC by AC3 Technologies — C shim for the MPC OS (VST2) wrapper.
 * The engine is a Rust static library (engine/, crate ominous_engine);
 * this file only adapts its FFI to the family's mpc_engine_t interface
 * declared in mpc-vst-plugins/wrapper/engine.h. Instrument: render(),
 * midi() and song_pos() (arp sync); process() is NULL. */
#include "engine.h"
#include <stddef.h>

extern void *ominous_create(const char *data_dir);
extern void ominous_destroy(void *inst);
extern void ominous_midi(void *inst, const uint8_t *msg, int len);
extern void ominous_set_param(void *inst, const char *key, const char *val);
extern int ominous_get_param(void *inst, const char *key, char *buf, int buf_len);
extern void ominous_render(void *inst, int16_t *out_lr, int frames);
extern void ominous_song_pos(void *inst, double ppq, double bpm, int playing, int frames);

static const mpc_engine_t OMINOUS_ENGINE = {
    ominous_create,
    ominous_destroy,
    ominous_midi,
    ominous_set_param,
    ominous_get_param,
    ominous_render,
    NULL, /* process: an instrument, not an effect */
    ominous_song_pos,
};

const mpc_engine_t *mpc_engine(void) { return &OMINOUS_ENGINE; }
