// C interface of the engine. Call everything from one thread.
#include <stdbool.h>
#include <stdint.h>

typedef struct GsCanvas GsCanvas;

typedef struct {
    float x, y;       // surface pixels
    float pressure;   // 0..1, or negative when the input has none
    double time_ms;
} GsSample;

typedef struct {
    uint32_t view;    // 0 colour, 1 gray, 2 values
    uint32_t groups;  // 2..12
    bool fitted;
    float sigma;      // simplification, canvas pixels
    bool lightness;   // false: Rec.601 luma
    uint32_t outline; // 0 off, 1 over, 2 lines, 3 inverted lines
    float outline_width;  // screen pixels
    uint32_t palette; // 0 grays, 1 sepia, 2 cool, 3 hues
    int32_t selected; // value group to single out, or -1
    bool isolate;     // hide the other groups instead of colouring it
    uint8_t r, g, b;  // selection colour
    float brightness; // -0.5..0.5
    float contrast;   // 0.5..2
    float saturation; // 0..2
    bool flip;
} GsSettings;

typedef struct {
    uint32_t count;       // borders in the value scale; groups are one more
    uint16_t cuts[11];    // first value of each group after the darkest, 1..255
    uint8_t colours[36];  // r, g, b of each group
    uint32_t histogram[256];
} GsInfo;

typedef struct {
    uint8_t r, g, b;
    uint8_t value;    // 0..100
    uint32_t group;
} GsPick;

typedef struct {
    uint32_t kind;    // 0 off, 1 columns and rows, 2 squares
    uint32_t cols, rows;
    uint32_t squares; // along the shorter side
    uint8_t r, g, b;
    float opacity;    // 0..1
    float width;      // screen pixels
    bool diagonals;
    bool labels;
    bool zoom;        // fill the screen with a focused cell
    bool hide;        // hide the other cells instead of dimming them
} GsGrid;

typedef struct {
    float size;       // canvas pixels
    float opacity;    // 0..1
    uint8_t r, g, b;
    bool erase;
} GsBrush;

// `layer` is a CAMetalLayer. `rgba` is width*height*4 bytes and starts a new
// study; null resumes the one in `folder`, or shows a test picture of the given
// size. `folder` (UTF-8, may be null) is where the study is saved.
// Returns null if the GPU cannot be used.
GsCanvas *gs_create(void *layer, uint32_t surface_width, uint32_t surface_height,
                    const uint8_t *rgba, uint32_t width, uint32_t height, const char *folder);
// A small picture of the study in `folder`, paint included. `rgba` must hold
// max_side * max_side * 4 bytes. False if there is no readable study there.
bool gs_thumbnail(const char *folder, uint32_t max_side, uint8_t *rgba,
                  uint32_t *width, uint32_t *height);

void gs_destroy(GsCanvas *canvas);
void gs_resize(GsCanvas *canvas, uint32_t surface_width, uint32_t surface_height);
void gs_settings(GsCanvas *canvas, GsSettings settings);
void gs_grid(GsCanvas *canvas, GsGrid grid);
void gs_brush(GsCanvas *canvas, GsBrush brush);
// Focuses the cell at a point in surface pixels; false if there is none.
bool gs_focus_at(GsCanvas *canvas, float x, float y);
void gs_clear_focus(GsCanvas *canvas);
// Moves the focus to the next or previous cell in reading order.
void gs_focus_step(GsCanvas *canvas, bool forward);
void gs_draw(GsCanvas *canvas, const GsSample *samples, uintptr_t count);
void gs_predict(GsCanvas *canvas, const GsSample *samples, uintptr_t count);
void gs_end_stroke(GsCanvas *canvas);
void gs_cancel_stroke(GsCanvas *canvas);
void gs_undo(GsCanvas *canvas, bool redo);
void gs_render(GsCanvas *canvas);

void gs_info(const GsCanvas *canvas, GsInfo *info);
void gs_set_cut(GsCanvas *canvas, uint32_t index, uint16_t value);
void gs_reset_cuts(GsCanvas *canvas);
// The colour and value at a point in surface pixels.
bool gs_pick(const GsCanvas *canvas, float x, float y, GsPick *pick);
// Marks the part to keep, between two corners in surface pixels.
void gs_set_crop(GsCanvas *canvas, bool on, float x0, float y0, float x1, float y1);
// Writes the marked part as a new study in `folder`.
bool gs_crop_into(const GsCanvas *canvas, const char *folder);
void gs_image_size(const GsCanvas *canvas, uint32_t *width, uint32_t *height);
// Grid cell size in image pixels; false without a grid.
bool gs_cell_size(const GsCanvas *canvas, float *width, float *height);
// The picture as shown, at full size. `rgba` holds width*height*4 bytes.
bool gs_export(const GsCanvas *canvas, uint8_t *rgba);
