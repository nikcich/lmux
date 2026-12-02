#include <stdlib.h>
#include <string.h>
#include <ghostty/vt.h>

typedef struct {
  uint32_t cp;
  uint32_t extra[7];
  uint8_t fg[3];
  uint8_t bg[3];
  uint8_t ul[3];
  uint8_t ul_has;
  uint16_t flags;
  uint8_t has_bg;
  uint8_t selected;
  uint8_t wide;
  uint8_t pad;
} LCell;

typedef struct {
  GhosttyTerminal term;
  GhosttyRenderState rs;
  GhosttyRenderStateRowIterator rows;
  GhosttyRenderStateRowCells cells;
  GhosttySelectionGesture gesture;
  GhosttySelectionGestureEvent ev_press, ev_drag, ev_release, ev_tick;
  GhosttyMouseEncoder mouse;
  GhosttyMouseEvent mouse_ev;
  GhosttySearch search;
  struct LNote { char *title; char *body; } notes[16];
  int note_count;
  uint8_t *resp;
  size_t resp_len, resp_cap;
  int bell;
} LTerm;

static void on_write_pty(GhosttyTerminal t, void *ud, const uint8_t *data, size_t len) {
  LTerm *lt = ud;
  if (lt->resp_len + len > lt->resp_cap) {
    lt->resp_cap = (lt->resp_len + len) * 2;
    lt->resp = realloc(lt->resp, lt->resp_cap);
  }
  memcpy(lt->resp + lt->resp_len, data, len);
  lt->resp_len += len;
}

static void on_notification(GhosttyTerminal t, void *ud, const GhosttyTerminalDesktopNotification *n) {
  LTerm *lt = ud;
  if (lt->note_count >= 16) return;
  struct LNote *slot = &lt->notes[lt->note_count++];
  slot->title = strndup((const char *)n->title.ptr ? (const char *)n->title.ptr : "", n->title.len);
  slot->body = strndup((const char *)n->body.ptr ? (const char *)n->body.ptr : "", n->body.len);
}

static void on_bell(GhosttyTerminal t, void *ud) {
  ((LTerm *)ud)->bell = 1;
}

LTerm *lt_new(uint16_t cols, uint16_t rows) {
  LTerm *lt = calloc(1, sizeof(LTerm));
  if (ghostty_terminal_new(NULL, &lt->term, cols, rows) != GHOSTTY_SUCCESS) return NULL;
  ghostty_render_state_new(NULL, &lt->rs);
  ghostty_render_state_row_iterator_new(NULL, &lt->rows);
  ghostty_render_state_row_cells_new(NULL, &lt->cells);
  ghostty_selection_gesture_new(NULL, &lt->gesture);
  ghostty_selection_gesture_event_new(NULL, &lt->ev_press, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
  ghostty_selection_gesture_event_new(NULL, &lt->ev_drag, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG);
  ghostty_selection_gesture_event_new(NULL, &lt->ev_release, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE);
  ghostty_selection_gesture_event_new(NULL, &lt->ev_tick, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK);
  ghostty_mouse_encoder_new(NULL, &lt->mouse);
  ghostty_mouse_event_new(NULL, &lt->mouse_ev);
  bool yes = true;
  ghostty_mouse_encoder_set(lt->mouse, GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL, &yes);
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_USERDATA, lt);
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_WRITE_PTY, (const void *)on_write_pty);
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_BELL, (const void *)on_bell);
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_DESKTOP_NOTIFICATION, (const void *)on_notification);
  return lt;
}

void lt_free(LTerm *lt) {
  for (int i = 0; i < lt->note_count; i++) { free(lt->notes[i].title); free(lt->notes[i].body); }
  if (lt->search) ghostty_search_free(lt->search);
  ghostty_selection_gesture_free(lt->gesture, lt->term);
  ghostty_selection_gesture_event_free(lt->ev_press);
  ghostty_selection_gesture_event_free(lt->ev_drag);
  ghostty_selection_gesture_event_free(lt->ev_release);
  ghostty_selection_gesture_event_free(lt->ev_tick);
  ghostty_mouse_encoder_free(lt->mouse);
  ghostty_mouse_event_free(lt->mouse_ev);
  ghostty_render_state_row_cells_free(lt->cells);
  ghostty_render_state_row_iterator_free(lt->rows);
  ghostty_render_state_free(lt->rs);
  ghostty_terminal_free(lt->term);
  free(lt->resp);
  free(lt);
}

void lt_write(LTerm *lt, const uint8_t *data, size_t len) {
  ghostty_terminal_vt_write(lt->term, data, len);
}

void lt_resize(LTerm *lt, uint16_t cols, uint16_t rows, uint32_t cw, uint32_t ch) {
  ghostty_terminal_resize(lt->term, cols, rows, cw, ch);
}

size_t lt_take_response(LTerm *lt, uint8_t *out, size_t cap) {
  size_t n = lt->resp_len < cap ? lt->resp_len : cap;
  memcpy(out, lt->resp, n);
  memmove(lt->resp, lt->resp + n, lt->resp_len - n);
  lt->resp_len -= n;
  return n;
}

int lt_take_bell(LTerm *lt) {
  int b = lt->bell;
  lt->bell = 0;
  return b;
}

void lt_scroll(LTerm *lt, intptr_t delta) {
  GhosttyTerminalScrollViewport b;
  memset(&b, 0, sizeof b);
  b.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA;
  b.value.delta = delta;
  ghostty_terminal_scroll_viewport(lt->term, b);
}

void lt_scroll_bottom(LTerm *lt) {
  GhosttyTerminalScrollViewport b;
  memset(&b, 0, sizeof b);
  b.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM;
  ghostty_terminal_scroll_viewport(lt->term, b);
}

void lt_scroll_top(LTerm *lt) {
  GhosttyTerminalScrollViewport b;
  memset(&b, 0, sizeof b);
  b.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP;
  ghostty_terminal_scroll_viewport(lt->term, b);
}

void lt_scroll_row(LTerm *lt, size_t row) {
  GhosttyTerminalScrollViewport b;
  memset(&b, 0, sizeof b);
  b.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW;
  b.value.row = row;
  ghostty_terminal_scroll_viewport(lt->term, b);
}

int lt_scrollbar(LTerm *lt, uint64_t *total, uint64_t *offset, uint64_t *len) {
  GhosttyTerminalScrollbar sb;
  memset(&sb, 0, sizeof sb);
  if (ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_SCROLLBAR, &sb) != GHOSTTY_SUCCESS) return 0;
  *total = sb.total;
  *offset = sb.offset;
  *len = sb.len;
  return 1;
}

int lt_alt_screen(LTerm *lt) {
  GhosttyTerminalScreen s = GHOSTTY_TERMINAL_SCREEN_PRIMARY;
  if (ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &s) != GHOSTTY_SUCCESS) return 0;
  return s == GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
}

int lt_mode(LTerm *lt, uint16_t value, int ansi) {
  GhosttyTerminalModeConfig m;
  m.mode = ghostty_mode_new(value, ansi != 0);
  m.value = false;
  if (ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_MODE, &m) != GHOSTTY_SUCCESS) return 0;
  return m.value ? 1 : 0;
}

int lt_mouse_tracking(LTerm *lt) {
  return lt_mode(lt, 9, 0) || lt_mode(lt, 1000, 0) || lt_mode(lt, 1002, 0) || lt_mode(lt, 1003, 0);
}

/* action: 0 press 1 release 2 motion. button: 0 none, 1 left, 2 right, 3 middle, 4 wheel up, 5 wheel down, 6/7 wheel left/right */
size_t lt_mouse_encode(LTerm *lt, int action, int button, unsigned mods, float x, float y,
                       uint32_t sw, uint32_t sh, uint32_t cw, uint32_t ch, uint32_t pad,
                       int any_pressed, uint8_t *out, size_t cap) {
  ghostty_mouse_encoder_set_from_terminal(lt->mouse, lt->term);
  GhosttyMouseEncoderSize size = GHOSTTY_INIT_SIZED(GhosttyMouseEncoderSize);
  size.screen_width = sw;
  size.screen_height = sh;
  size.cell_width = cw;
  size.cell_height = ch;
  size.padding_top = pad;
  size.padding_bottom = pad;
  size.padding_left = pad;
  size.padding_right = pad;
  ghostty_mouse_encoder_set(lt->mouse, GHOSTTY_MOUSE_ENCODER_OPT_SIZE, &size);
  bool pressed = any_pressed != 0;
  ghostty_mouse_encoder_set(lt->mouse, GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED, &pressed);
  ghostty_mouse_event_set_action(lt->mouse_ev, (GhosttyMouseAction)action);
  if (button == 0) ghostty_mouse_event_clear_button(lt->mouse_ev);
  else ghostty_mouse_event_set_button(lt->mouse_ev, (GhosttyMouseButton)button);
  ghostty_mouse_event_set_mods(lt->mouse_ev, (GhosttyMods)mods);
  GhosttyMousePosition pos = {.x = x, .y = y};
  ghostty_mouse_event_set_position(lt->mouse_ev, pos);
  size_t written = 0;
  if (ghostty_mouse_encoder_encode(lt->mouse, lt->mouse_ev, out, cap, &written) != GHOSTTY_SUCCESS) return 0;
  return written;
}

static int grid_ref_at(LTerm *lt, int x, int y, GhosttyGridRef *ref) {
  GhosttyPoint p;
  memset(&p, 0, sizeof p);
  p.tag = GHOSTTY_POINT_TAG_VIEWPORT;
  p.value.coordinate.x = (uint16_t)x;
  p.value.coordinate.y = (uint32_t)y;
  return ghostty_terminal_grid_ref(lt->term, p, ref) == GHOSTTY_SUCCESS;
}

static void install(LTerm *lt, GhosttySelection *sel) {
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_SELECTION, sel);
}

void lt_select_clear(LTerm *lt) {
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_SELECTION, NULL);
  ghostty_selection_gesture_reset(lt->gesture, lt->term);
}

int lt_has_selection(LTerm *lt) {
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  return ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_SELECTION, &sel) == GHOSTTY_SUCCESS;
}

void lt_select_all(LTerm *lt) {
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  if (ghostty_terminal_select_all(lt->term, &sel) == GHOSTTY_SUCCESS) install(lt, &sel);
}

static void set_pos_and_ref(GhosttySelectionGestureEvent ev, double px, double py, GhosttyGridRef *ref, int has_ref) {
  GhosttySurfacePosition pos = {.x = px, .y = py};
  ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION, &pos);
  ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF, has_ref ? (const void *)ref : NULL);
}

void lt_sel_press(LTerm *lt, int col, int row, double px, double py, uint64_t time_ns) {
  GhosttyGridRef ref;
  if (!grid_ref_at(lt, col, row, &ref)) return;
  set_pos_and_ref(lt->ev_press, px, py, &ref, 1);
  double dist = 6.0;
  uint64_t interval = 450ull * 1000000ull;
  ghostty_selection_gesture_event_set(lt->ev_press, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE, &dist);
  ghostty_selection_gesture_event_set(lt->ev_press, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS, &interval);
  ghostty_selection_gesture_event_set(lt->ev_press, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS, &time_ns);
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  GhosttyResult r = ghostty_selection_gesture_event(lt->gesture, lt->term, lt->ev_press, &sel);
  if (r == GHOSTTY_SUCCESS) install(lt, &sel);
  else ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_SELECTION, NULL);
}

static void fill_geometry(GhosttySelectionGestureEvent ev, uint32_t cols, uint32_t cw, uint32_t pad, uint32_t sh, int rect) {
  GhosttySelectionGestureGeometry g = {.columns = cols, .cell_width = cw, .padding_left = pad, .screen_height = sh};
  ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY, &g);
  bool r = rect != 0;
  ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE, &r);
}

/* returns autoscroll direction: 0 none, 1 up, 2 down */
int lt_sel_drag(LTerm *lt, int col, int row, double px, double py,
                uint32_t cols, uint32_t cw, uint32_t pad, uint32_t sh, int rect) {
  GhosttyGridRef ref;
  int has = grid_ref_at(lt, col, row, &ref);
  set_pos_and_ref(lt->ev_drag, px, py, &ref, has);
  fill_geometry(lt->ev_drag, cols, cw, pad, sh, rect);
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  if (ghostty_selection_gesture_event(lt->gesture, lt->term, lt->ev_drag, &sel) == GHOSTTY_SUCCESS) install(lt, &sel);
  GhosttySelectionGestureAutoscroll a = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE;
  ghostty_selection_gesture_get(lt->gesture, lt->term, GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL, &a);
  return (int)a;
}

int lt_sel_tick(LTerm *lt, int col, int row, double px, double py,
                uint32_t cols, uint32_t cw, uint32_t pad, uint32_t sh, int rect) {
  GhosttyPointCoordinate vp = {.x = (uint16_t)col, .y = (uint32_t)row};
  ghostty_selection_gesture_event_set(lt->ev_tick, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT, &vp);
  GhosttySurfacePosition pos = {.x = px, .y = py};
  ghostty_selection_gesture_event_set(lt->ev_tick, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION, &pos);
  fill_geometry(lt->ev_tick, cols, cw, pad, sh, rect);
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  if (ghostty_selection_gesture_event(lt->gesture, lt->term, lt->ev_tick, &sel) == GHOSTTY_SUCCESS) install(lt, &sel);
  GhosttySelectionGestureAutoscroll a = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE;
  ghostty_selection_gesture_get(lt->gesture, lt->term, GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL, &a);
  return (int)a;
}

void lt_sel_release(LTerm *lt, int col, int row, int valid) {
  GhosttyGridRef ref;
  int has = valid && grid_ref_at(lt, col, row, &ref);
  ghostty_selection_gesture_event_set(lt->ev_release, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF, has ? (const void *)&ref : NULL);
  ghostty_selection_gesture_event(lt->gesture, lt->term, lt->ev_release, NULL);
}

void lt_sel_extend(LTerm *lt, int col, int row) {
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  if (ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_SELECTION, &sel) != GHOSTTY_SUCCESS) return;
  GhosttyGridRef ref;
  if (!grid_ref_at(lt, col, row, &ref)) return;
  sel.end = ref;
  install(lt, &sel);
}

/* Copies the selected text (wrapped lines joined, trailing blanks trimmed). Returns length or 0. */
size_t lt_selection_text(LTerm *lt, uint8_t *out, size_t cap) {
  GhosttySelection sel;
  memset(&sel, 0, sizeof sel);
  if (ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_SELECTION, &sel) != GHOSTTY_SUCCESS) return 0;
  GhosttyFormatter f = NULL;
  if (ghostty_formatter_terminal_new(NULL, &f, lt->term) != GHOSTTY_SUCCESS) return 0;
  bool yes = true;
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_UNWRAP, &yes);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_TRIM, &yes);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_SELECTION, &sel);
  uint8_t *buf = NULL;
  size_t len = 0;
  size_t n = 0;
  if (ghostty_formatter_format_alloc(f, NULL, &buf, &len) == GHOSTTY_SUCCESS && buf) {
    n = len < cap ? len : cap;
    memcpy(out, buf, n);
    ghostty_free(NULL, buf, len);
  }
  ghostty_formatter_free(f);
  return n;
}

size_t lt_hyperlink_at(LTerm *lt, int col, int row, uint8_t *out, size_t cap) {
  GhosttyGridRef ref;
  if (!grid_ref_at(lt, col, row, &ref)) return 0;
  size_t written = 0;
  if (ghostty_grid_ref_hyperlink_uri(&ref, out, cap, &written) != GHOSTTY_SUCCESS) return 0;
  return written;
}

size_t lt_title(LTerm *lt, uint8_t *out, size_t cap) {
  GhosttyString s;
  memset(&s, 0, sizeof s);
  if (ghostty_terminal_get(lt->term, GHOSTTY_TERMINAL_DATA_TITLE, &s) != GHOSTTY_SUCCESS || !s.ptr) return 0;
  size_t n = s.len < cap ? s.len : cap;
  memcpy(out, s.ptr, n);
  return n;
}

/* Fills out[cols*rows]. Returns 0 on success. */
int lt_snapshot(LTerm *lt, LCell *out, int cols, int rows,
                int *cx, int *cy, int *cvis, int *cstyle, int *cblink,
                uint8_t *dfg, uint8_t *dbg) {
  if (ghostty_render_state_update(lt->rs, lt->term) != GHOSTTY_SUCCESS) return 1;

  GhosttyRenderStateColors colors = GHOSTTY_INIT_SIZED(GhosttyRenderStateColors);
  ghostty_render_state_get(lt->rs, GHOSTTY_RENDER_STATE_DATA_COLORS, &colors);
  dfg[0] = colors.foreground.r; dfg[1] = colors.foreground.g; dfg[2] = colors.foreground.b;
  dbg[0] = colors.background.r; dbg[1] = colors.background.g; dbg[2] = colors.background.b;

  GhosttyRenderStateCursor cur = GHOSTTY_INIT_SIZED(GhosttyRenderStateCursor);
  ghostty_render_state_get(lt->rs, GHOSTTY_RENDER_STATE_DATA_CURSOR, &cur);
  *cvis = cur.visible && cur.viewport_has_value;
  *cx = cur.viewport_x;
  *cy = cur.viewport_y;
  *cstyle = (int)cur.visual_style;
  *cblink = cur.blinking ? 1 : 0;

  memset(out, 0, sizeof(LCell) * (size_t)cols * rows);
  ghostty_render_state_get(lt->rs, GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR, &lt->rows);

  int y = 0;
  while (y < rows && ghostty_render_state_row_iterator_next(lt->rows)) {
    ghostty_render_state_row_get(lt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS, &lt->cells);
    int x = 0;
    while (x < cols && ghostty_render_state_row_cells_next(lt->cells)) {
      LCell *c = &out[y * cols + x];
      uint32_t glen = 0;
      ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN, &glen);
      if (glen > 0) {
        uint32_t cps[8] = {0, 0, 0, 0, 0, 0, 0, 0};
        GhosttyCodepointBuffer buf = {.ptr = cps, .cap = 8};
        ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF, &buf);
        c->cp = buf.len > 0 ? cps[0] : 0;
        for (int i = 1; i < 8 && (size_t)i < buf.len; i++) c->extra[i - 1] = cps[i];
      }
      GhosttyStyle st;
      memset(&st, 0, sizeof st);
      ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE, &st);
      c->flags = (uint16_t)st.flags;
      GhosttyColorRgb col;
      if (ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR, &col) == GHOSTTY_SUCCESS) {
        c->fg[0] = col.r; c->fg[1] = col.g; c->fg[2] = col.b;
      } else {
        memcpy(c->fg, dfg, 3);
      }
      if (ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR, &col) == GHOSTTY_SUCCESS) {
        c->bg[0] = col.r; c->bg[1] = col.g; c->bg[2] = col.b;
        c->has_bg = 1;
      }
      if (st.underline_color.tag == GHOSTTY_STYLE_COLOR_RGB) {
        c->ul[0] = st.underline_color.value.rgb.r;
        c->ul[1] = st.underline_color.value.rgb.g;
        c->ul[2] = st.underline_color.value.rgb.b;
        c->ul_has = 1;
      } else if (st.underline_color.tag == GHOSTTY_STYLE_COLOR_PALETTE) {
        GhosttyColorRgb p = colors.palette[st.underline_color.value.palette];
        c->ul[0] = p.r; c->ul[1] = p.g; c->ul[2] = p.b;
        c->ul_has = 1;
      }
      GhosttyCell raw = 0;
      if (ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW, &raw) == GHOSTTY_SUCCESS) {
        int wide = 0;
        if (ghostty_cell_get(raw, GHOSTTY_CELL_DATA_WIDE, &wide) == GHOSTTY_SUCCESS) c->wide = (uint8_t)wide;
      }
      bool sel = false;
      ghostty_render_state_row_cells_get(lt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED, &sel);
      c->selected = sel;
      x++;
    }
    y++;
  }
  ghostty_render_state_clean(lt->rs);
  return 0;
}

/* Sets/updates the needle (empty clears) and runs the search. Returns the total match count. */
size_t lt_search_set(LTerm *lt, const uint8_t *needle, size_t n) {
  if (!lt->search) {
    if (ghostty_search_new(NULL, &lt->search, lt->term) != GHOSTTY_SUCCESS) return 0;
  }
  GhosttyString str = {.ptr = needle, .len = n};
  ghostty_search_set(lt->search, GHOSTTY_SEARCH_OPT_NEEDLE, n ? (const void *)&str : NULL);
  if (n == 0) return 0;
  ghostty_search_run(lt->search);
  size_t total = 0;
  ghostty_search_get(lt->search, GHOSTTY_SEARCH_DATA_TOTAL_MATCHES, &total);
  return total;
}

/* dir > 0: toward older content. Returns 1 when a match is selected (and installed as the selection). */
int lt_search_step(LTerm *lt, int dir, size_t *index, size_t *total) {
  if (!lt->search) return 0;
  GhosttyResult r = dir > 0 ? ghostty_search_select_next(lt->search) : ghostty_search_select_prev(lt->search);
  *total = 0;
  ghostty_search_get(lt->search, GHOSTTY_SEARCH_DATA_TOTAL_MATCHES, total);
  if (r != GHOSTTY_SUCCESS) return 0;
  size_t idx = 0;
  if (ghostty_search_get(lt->search, GHOSTTY_SEARCH_DATA_SELECTED_INDEX, &idx) == GHOSTTY_SUCCESS) *index = idx;
  GhosttySelection m;
  memset(&m, 0, sizeof m);
  if (ghostty_search_get(lt->search, GHOSTTY_SEARCH_DATA_SELECTED_MATCH, &m) == GHOSTTY_SUCCESS) install(lt, &m);
  return 1;
}

void lt_search_end(LTerm *lt) {
  if (lt->search) {
    ghostty_search_set(lt->search, GHOSTTY_SEARCH_OPT_NEEDLE, NULL);
    ghostty_search_free(lt->search);
    lt->search = NULL;
  }
  lt_select_clear(lt);
}

/* Writes (x0,y0,x1,y1) viewport quadruples for matches in view. Returns the number of matches. */
size_t lt_search_matches(LTerm *lt, int *out, size_t max) {
  if (!lt->search) return 0;
  GhosttySelection buf[256];
  GhosttySelectionBuffer sb = {.ptr = buf, .cap = 256, .len = 0};
  if (ghostty_search_get(lt->search, GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES, &sb) != GHOSTTY_SUCCESS) return 0;
  size_t n = 0;
  for (size_t i = 0; i < sb.len && n < max; i++) {
    GhosttyPointCoordinate a, b;
    if (ghostty_terminal_point_from_grid_ref(lt->term, &buf[i].start, GHOSTTY_POINT_TAG_VIEWPORT, &a) != GHOSTTY_SUCCESS) continue;
    if (ghostty_terminal_point_from_grid_ref(lt->term, &buf[i].end, GHOSTTY_POINT_TAG_VIEWPORT, &b) != GHOSTTY_SUCCESS) continue;
    out[n * 4 + 0] = a.x; out[n * 4 + 1] = (int)a.y; out[n * 4 + 2] = b.x; out[n * 4 + 3] = (int)b.y;
    n++;
  }
  return n;
}

/* palette: 256*3 bytes or NULL for the library default; cursor may be NULL. */
void lt_set_theme(LTerm *lt, const uint8_t *fg, const uint8_t *bg, const uint8_t *cursor, const uint8_t *palette) {
  GhosttyColorRgb f = {fg[0], fg[1], fg[2]};
  GhosttyColorRgb b = {bg[0], bg[1], bg[2]};
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, &f);
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, &b);
  if (cursor) {
    GhosttyColorRgb c = {cursor[0], cursor[1], cursor[2]};
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_COLOR_CURSOR, &c);
  } else {
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_COLOR_CURSOR, NULL);
  }
  if (palette) {
    GhosttyColorRgb pal[256];
    for (int i = 0; i < 256; i++) { pal[i].r = palette[i * 3]; pal[i].g = palette[i * 3 + 1]; pal[i].b = palette[i * 3 + 2]; }
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, pal);
  } else {
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, NULL);
  }
}

/* lines == 0 means unlimited */
void lt_set_scrollback(LTerm *lt, size_t lines) {
  size_t v = lines == 0 ? (size_t)-1 : lines;
  ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &v);
}

/* style: -1 library default, else GhosttyCursorStyle. blink: -1 default, 0/1 */
void lt_set_cursor_default(LTerm *lt, int style, int blink) {
  if (style < 0) {
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE, NULL);
  } else {
    GhosttyCursorStyle s = (GhosttyCursorStyle)style;
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE, &s);
  }
  if (blink < 0) {
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_BLINK, NULL);
  } else {
    bool b = blink != 0;
    ghostty_terminal_set(lt->term, GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_BLINK, &b);
  }
}

/* Pops the oldest queued OSC 9/777 notification. Returns 1 if one was written. */
int lt_take_notification(LTerm *lt, uint8_t *title, size_t tcap, size_t *tlen, uint8_t *body, size_t bcap, size_t *blen) {
  if (lt->note_count == 0) return 0;
  struct LNote n = lt->notes[0];
  memmove(&lt->notes[0], &lt->notes[1], sizeof(struct LNote) * (size_t)(lt->note_count - 1));
  lt->note_count--;
  size_t tl = strlen(n.title), bl = strlen(n.body);
  *tlen = tl < tcap ? tl : tcap;
  *blen = bl < bcap ? bl : bcap;
  memcpy(title, n.title, *tlen);
  memcpy(body, n.body, *blen);
  free(n.title);
  free(n.body);
  return 1;
}
