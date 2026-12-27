#pragma once
#include <stdint.h>
// No screen ID, HWND, PID, system key or native message is accepted from the wire.
// The backend owns the process and the capture module selects one of its windows.
#ifdef __cplusplus
extern "C" {
#endif
typedef struct {
    uint32_t pid;
    uintptr_t window;
    int width, height;
} BrowserWindow;
typedef struct {
    int kind, x, y, dx, dy, key, flags, buttons, clicks;
} BrowserEvent;
enum { MOVE=1, PRESS, RELEASE, SCROLL, KEY_DOWN, KEY_UP, TEXT, ADDRESS, CLOSE_BROWSER };
int rb_frame(BrowserWindow *target, uint8_t *buffer, int capacity);
int rb_input(const BrowserWindow *target, const BrowserEvent *event, const uint16_t *text, int length);
#ifdef __cplusplus
}
#endif
