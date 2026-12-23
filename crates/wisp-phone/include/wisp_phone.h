#ifndef WISP_PHONE_H
#define WISP_PHONE_H

#include <stdbool.h>
#include <stdint.h>

/// Hears what happens: JSON, only good until it returns.
typedef void (*wisp_told)(const char *json);
/// Hears an ask's answer: its id, whether it worked, and JSON (the answer, or a message in quotes).
typedef void (*wisp_done)(uint64_t id, bool ok, const char *json);

/// Starts the engine once: config is JSON with "dir", "name" and "model".
bool wisp_start(const char *config, wisp_told told);
/// Asks for something; `done` is called later, from another thread.
void wisp_call(uint64_t id, const char *method, const char *params, wisp_done done);

#endif
