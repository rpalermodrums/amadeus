#ifndef AMADEUS_PAD_H
#define AMADEUS_PAD_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PadEngine PadEngine;

typedef struct {
    int32_t tonal_center;
    int32_t octave;
    int32_t velocity;
    int32_t chord_degree;
    bool chord_is_seventh;
} AmadeusPadState;

/* Allocates a new PadEngine on the heap. Free with amadeus_pad_free(). */
PadEngine *amadeus_pad_new(void);
/* Frees a PadEngine allocated by amadeus_pad_new(). Passing NULL is a no-op. */
void amadeus_pad_free(PadEngine *engine);

void amadeus_pad_transpose(PadEngine *engine, int32_t delta);
void amadeus_pad_shift_octave(PadEngine *engine, int32_t delta);
void amadeus_pad_shift_velocity(PadEngine *engine, int32_t delta);
void amadeus_pad_cycle_scale(PadEngine *engine, int32_t delta);
void amadeus_pad_cycle_chord(PadEngine *engine, int32_t delta);
void amadeus_pad_toggle_seventh(PadEngine *engine);
void amadeus_pad_set_key_and_scale(PadEngine *engine, int32_t tonal_center, size_t scale_index);

AmadeusPadState amadeus_pad_get_state(const PadEngine *engine);

/* String getters always write valid UTF-8 and NUL-terminate out_buf when out_buf != NULL && cap > 0. */
void amadeus_pad_tonic_name(const PadEngine *engine, char *out_buf, size_t cap);
void amadeus_pad_scale_name(const PadEngine *engine, char *out_buf, size_t cap);
void amadeus_pad_chord_name(const PadEngine *engine, char *out_buf, size_t cap);

/* Returns MIDI note 0..127, or -1 if engine is NULL or (row, col) is out of bounds. */
int32_t amadeus_pad_key_info(
    const PadEngine *engine,
    size_t row,
    size_t col,
    char *out_label,
    size_t cap,
    int32_t *out_degree
);

void amadeus_pad_voicing_label(size_t row, size_t col, char *out_buf, size_t cap);
size_t amadeus_pad_voicing_notes(
    const PadEngine *engine,
    size_t row,
    size_t col,
    uint8_t *out_notes,
    size_t max_notes
);

#ifdef __cplusplus
}
#endif

#endif /* AMADEUS_PAD_H */
