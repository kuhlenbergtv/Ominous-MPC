/* TETRA by AC3 Technologies — C shim for the MPC OS (VST2) wrapper.
 * The engine is a Rust static library (engine/, crate tetra_engine);
 * this file only adapts its FFI to the family's mpc_engine_t interface
 * declared in mpc-vst-plugins/wrapper/engine.h. Instrument: render(),
 * midi() and song_pos() (arp sync); process() is NULL. */
#include "engine.h"
#include <stddef.h>

extern void *tetra_create(const char *data_dir);
extern void tetra_destroy(void *inst);
extern void tetra_midi(void *inst, const uint8_t *msg, int len);
extern void tetra_set_param(void *inst, const char *key, const char *val);
extern int tetra_get_param(void *inst, const char *key, char *buf, int buf_len);
extern void tetra_render(void *inst, int16_t *out_lr, int frames);
extern void tetra_song_pos(void *inst, double ppq, double bpm, int playing, int frames);

static const mpc_engine_t TETRA_ENGINE = {
    tetra_create,
    tetra_destroy,
    tetra_midi,
    tetra_set_param,
    tetra_get_param,
    tetra_render,
    NULL, /* process: an instrument, not an effect */
    tetra_song_pos,
};

const mpc_engine_t *mpc_engine(void) { return &TETRA_ENGINE; }
