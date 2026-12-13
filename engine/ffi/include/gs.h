// C interface of the engine. Call everything from one thread.
#include <stdbool.h>
#include <stdint.h>

typedef struct GsCanvas GsCanvas;

typedef struct {
    float x, y;       // surface pixels
    float pressure;   // 0..1, or negative when the input has none
    float tilt;       // 0 upright .. 1 flat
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
    float fade_reference; // 0..1, towards white
    uint32_t edges;       // 0 soft, 1 hard, 2 curved, 3 blocky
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
    uint32_t kind;    // 0 ink, 1 pencil, 2 marker, 3 airbrush
    uint32_t pattern; // 0 solid, 1 dashed, 2 dotted
    float smoothing;  // 0..0.95
    float curve;      // power applied to pressure
    bool mirror_x, mirror_y;
    bool straight;    // draw straight lines
} GsBrush;

typedef struct {
    uint32_t id;
    bool visible;
    float opacity;    // 0..1
    uint32_t blend;   // 0 normal, 1 multiply, 2 screen, 3 overlay
    bool clip;        // to the layer below
    bool locked;
} GsLayer;

typedef struct {
    uint32_t count;
    uint32_t active;  // id of the layer being drawn on
    GsLayer layers[8]; // bottom first
} GsLayers;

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

void gs_layers(const GsCanvas *canvas, GsLayers *layers);
// 0 add, 1 duplicate, 2 remove, 3 move up, 4 move down, 5 merge down.
void gs_layer_action(GsCanvas *canvas, uint32_t action);
void gs_select_layer(GsCanvas *canvas, uint32_t id);
// Sets looks and lock of the active layer; the id is ignored.
void gs_layer_props(GsCanvas *canvas, GsLayer layer);
// Puts another picture (width*height*4 bytes) under the drawing.
void gs_replace_reference(GsCanvas *canvas, const uint8_t *rgba, uint32_t width, uint32_t height);

// Extends the outline of a selection, then picks up what it encloses on the
// active layer (false if there is no paint there).
void gs_trace_selection(GsCanvas *canvas, const GsSample *samples, size_t count);
bool gs_lift_selection(GsCanvas *canvas);
// Drags the lifted paint from one surface point to another and sets its size
// and angle (radians clockwise).
void gs_drag_selection(GsCanvas *canvas, float from_x, float from_y, float to_x,
                       float to_y, float scale, float turn);
// 0 keeps it, 1 deletes it, 2 puts it back.
void gs_finish_selection(GsCanvas *canvas, uint32_t how);
// 0 with no selection, 1 while outlining, 2 with paint lifted.
uint32_t gs_selection_state(const GsCanvas *canvas);
// Fills the closed area at a surface point with the brush's colour.
void gs_fill(GsCanvas *canvas, float x, float y);
// Waits until the study is on disk. `canvas` may be null.
void gs_flush(const GsCanvas *canvas);
// The test picture, `width`*`height`*4 bytes.
void gs_sample_picture(uint32_t width, uint32_t height, uint8_t *rgba);
// Writes the study as a layered Photoshop file.
bool gs_export_psd(const GsCanvas *canvas, const char *path);

// Treats what lies outside a subject mask (width*height bytes over the whole
// canvas): mode 0 keeps the background, 1 whitens it, 2 blurs it.
void gs_set_subject(GsCanvas *canvas, const uint8_t *mask, uint32_t width, uint32_t height,
                    uint32_t mode);
// Keeps only what is near tapped points; adds one (surface pixels), with
// `radius` in canvas pixels.
void gs_add_focus_point(GsCanvas *canvas, float x, float y, float radius, uint32_t mode);
// Shows the whole photo again.
void gs_clear_background(GsCanvas *canvas);
// The photo as imported (width*height*4 bytes).
bool gs_photo(const GsCanvas *canvas, uint8_t *rgba);
// Writes every study under `studies` into `file`, flushing `canvas` (may be
// null) first. Returns how many, or -1.
int32_t gs_backup(const GsCanvas *canvas, const char *studies, const char *file);
// Adds the studies in `file` that are not there yet. Returns how many, or -1.
int32_t gs_restore(const char *file, const char *studies);
// The photo, a notan, three and six values on one page. Call with a null `rgba`
// for the size first.
void gs_study_sheet(const GsCanvas *canvas, uint32_t *width, uint32_t *height, uint8_t *rgba);
// A camera frame in `groups` values; `simplify` is the blur as a share of the
// longer side. Needs no canvas and may be called from any thread.
void gs_filter_frame(const uint8_t *rgba, uint32_t width, uint32_t height, uint32_t groups,
                     float simplify, bool lightness, uint8_t *out);

// Moves the view with two fingers: the point at `from` goes to `to`, scaled by
// `zoom` and turned clockwise by `turn` radians. In surface pixels.
void gs_navigate(GsCanvas *canvas, float from_x, float from_y, float to_x, float to_y,
                 float zoom, float turn);
// Call when the fingers lift: a view that is nearly upright becomes upright.
void gs_settle(GsCanvas *canvas);
void gs_reset_view(GsCanvas *canvas);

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
// Frees undo history when the system runs short of memory.
void gs_trim_memory(GsCanvas *canvas);
void gs_render(GsCanvas *canvas);

/* The size of each picture gs_check writes. */
void gs_check_size(const GsCanvas *canvas, uint32_t *width, uint32_t *height);

/* Compares a photo of the painting with the reference. corners: eight floats,
   x and y of the sheet in the photo from the top left, clockwise. out: four
   RGBA pictures (straightened, reference values, work values, difference).
   shares: how much is too light and too dark, 0 to 1. */
bool gs_check(const GsCanvas *canvas, const uint8_t *work, uint32_t width, uint32_t height,
              const float *corners, uint8_t *out, float *shares);

/* Step `step` of the painting plan: two RGBA pictures of gs_check_size, what to
   paint now and the sheet after it, and in `tone` the gray it lays down.
   Returns the number of values, or 0 past the end. */
uint32_t gs_plan_step(const GsCanvas *canvas, uint32_t step, bool dark_first, uint32_t paper,
                      uint8_t *out, uint8_t *tone, bool *chalk);

/* The white to keep, one picture of gs_check_size; returns the number of small
   highlights ringed, or -1. */
int32_t gs_whites(const GsCanvas *canvas, uint8_t *out);

/* The reference through a set of materials: n colours of three bytes and the
   swatch of each. kind 0 markers, 1 pencils or charcoal, 2 opaque paint,
   3 watercolour. paper: its tone in percent of white, or -1 if not left bare.
   out: reference and redrawn picture of gs_check_size; report: JSON. */
bool gs_materials(const GsCanvas *canvas, const uint8_t *colours, const uint32_t *swatches,
                  uint32_t n, uint32_t kind, int32_t paper, uint32_t limit, uint8_t *out,
                  uint8_t *report, uint32_t capacity);

/* How to mix the colour r g b, as JSON. water: the paper's tone, or -1. */
bool gs_mix(const uint8_t *colours, const uint32_t *swatches, uint32_t n, int32_t water, uint8_t r,
            uint8_t g, uint8_t b, uint8_t *report, uint32_t capacity);

/* A swatch's colour at x, y of a photo, corrected by white paper at
   white_x, white_y unless white_x is negative. */
void gs_swatch_colour(const uint8_t *rgba, uint32_t width, uint32_t height, float x, float y,
                      float white_x, float white_y, uint8_t *out);

/* A picture for working on paper. kind 0 edges; 1 warm and cool; 2 outlines to
   transfer (a pale, b mirrored); 3 value sketch a of a crop of shape aspect.
   Pass no rgba to learn the size. found: four floats, the shares warm and cool,
   or the sketch's crop as left, top, width, height. */
void gs_paper_picture(const GsCanvas *canvas, uint32_t kind, uint32_t a, uint32_t b, float aspect,
                      uint32_t *width, uint32_t *height, float *found, uint8_t *rgba);

/* Grid squares of `cell` cm on a drawing width x height cm; all 0 to count
   squares again. */
void gs_set_real_cell(GsCanvas *canvas, float cell, float width, float height);

/* Writes a part of the canvas, paint included, as a new study in `folder`. */
bool gs_cut_into(const GsCanvas *canvas, float left, float top, float width, float height,
                 const char *folder);

/* The A4 pages a drawing of this size in cm takes to transfer. */
void gs_transfer_pages(float width, float height, uint32_t *columns, uint32_t *rows,
                       bool *landscape);

/* The tone of a sheet photographed with white paper beside it, in percent. */
uint32_t gs_paper_tone(const uint8_t *rgba, uint32_t width, uint32_t height);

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
