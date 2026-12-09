// The layer between RmlUi and Rust: plain C functions over one instance, which holds a DirectX 11 device, what it
// draws on, and RmlUi with its documents. `src/ffi.rs` declares the same functions and is kept true to this file.
//
// A process has one instance at a time, since RmlUi keeps its state in the process. Every function is called from
// the thread that created the instance. Text is UTF-8, given with its length and no closing zero.
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ViRml ViRml;
// Where an instance's frames wait to be laid over the frames of the program it lives in (`frames.h`).
typedef struct ViRmlFrames ViRmlFrames;

// A message of RmlUi's. `level` is Rml::Log::Type: 1 an error, 2 a failed assertion, 3 a warning, 4 and 5 notes.
typedef void (*ViRmlLog)(void* user, int level, const char* message, size_t length);

typedef struct ViRmlOptions {
	int32_t width;
	int32_t height;
	// The window (HWND) the frames are shown in, with what is behind it showing through; null keeps the frames
	// in memory, to be read with vi_rml_read_pixels.
	void* window;
	// Not zero: drawn by the processor (WARP) and not by the graphics card.
	int32_t software;
	// Not null: the frames go there, to be laid over the frames a program presents, and `adapter` is the graphics
	// card (its LUID) that program draws with. `window` is then null.
	ViRmlFrames* frames;
	int64_t adapter;
	ViRmlLog log;
	void* log_user;
} ViRmlOptions;

enum ViRmlStatus {
	VI_RML_OK = 0,
	// The process has an instance already.
	VI_RML_BUSY = 1,
	// DirectX refused: `*hresult` says how.
	VI_RML_GRAPHICS = 2,
	// RmlUi refused: its message went to the log.
	VI_RML_REFUSED = 3,
	// No document has that number, or it has no element of that id.
	VI_RML_NOT_FOUND = 4,
	VI_RML_ARGUMENT = 5,
	// No frame was drawn: every texture of the frames is still being read. The next try may do.
	VI_RML_LATER = 6,
	// The swap chain is not Direct3D 12's: nothing is laid over it.
	VI_RML_FOREIGN = 7,
};

// What vi_rml_frames_present saw of the swap chain: its size, its DXGI_FORMAT, the graphics card of its device, and
// whether a frame was laid over it.
typedef struct ViRmlPresented {
	int32_t width;
	int32_t height;
	uint32_t format;
	int32_t drew;
	int64_t adapter;
} ViRmlPresented;

ViRmlFrames* vi_rml_frames_create(void);
// Only once no instance draws for it and no thread presents with it.
void vi_rml_frames_destroy(ViRmlFrames* frames);
// From the thread that presents `swap_chain` (an IDXGISwapChain), before it does: lays the newest frame over the
// back buffer. Never waits.
int32_t vi_rml_frames_present(ViRmlFrames* frames, void* swap_chain, ViRmlPresented* presented, int32_t* hresult);
// Where IDXGISwapChain::Present and IDXGISwapChain1::Present1 are in this process, for a hook.
int32_t vi_rml_present_functions(void** present, void** present1, int32_t* hresult);

int32_t vi_rml_create(const ViRmlOptions* options, ViRml** out, int32_t* hresult);
void vi_rml_destroy(ViRml* ui);
int32_t vi_rml_resize(ViRml* ui, int32_t width, int32_t height, int32_t* hresult);

// A font file (.ttf, .otf). A fallback font is asked for the characters the font of an element lacks. The file is
// the caller's own choice: `vi_rml_confine` does not hold it back.
int32_t vi_rml_load_font(ViRml* ui, const char* path, size_t path_length, int32_t fallback);

// From now on a document, and whatever it names (style sheets, images, templates), is read only from under these
// folders: `roots` are their paths, a line each. None at all lets no file be read. Before the first call any
// file is read.
int32_t vi_rml_confine(ViRml* ui, const char* roots, size_t roots_length);

// A loaded document is shown at once. Its number is never zero and never given again.
int32_t vi_rml_load_document(ViRml* ui, const char* path, size_t path_length, uint32_t* document);
// `url` is where the text is taken to come from: what it names (style sheets, images) is looked for beside it.
int32_t vi_rml_load_document_text(ViRml* ui, const char* rml, size_t rml_length, const char* url, size_t url_length,
	uint32_t* document);
int32_t vi_rml_close_document(ViRml* ui, uint32_t document);
int32_t vi_rml_show_document(ViRml* ui, uint32_t document, int32_t visible);

int32_t vi_rml_set_inner_rml(ViRml* ui, uint32_t document, const char* id, size_t id_length, const char* rml,
	size_t rml_length);
int32_t vi_rml_set_class(ViRml* ui, uint32_t document, const char* id, size_t id_length, const char* name,
	size_t name_length, int32_t on);
// One property of the element's own style, as a style sheet writes it: "left" and "120px". VI_RML_REFUSED for a
// property RmlUi does not know or a value it cannot read.
int32_t vi_rml_set_property(ViRml* ui, uint32_t document, const char* id, size_t id_length, const char* name,
	size_t name_length, const char* value, size_t value_length);

// Lays out and draws a frame, and shows it in the window if there is one. `*next_update` is how many seconds may
// pass before the next frame is due with nothing else changing: zero while something moves, infinite at rest.
int32_t vi_rml_render(ViRml* ui, double* next_update, int32_t* hresult);
// The last frame of an instance without a window: `width * height * 4` bytes, rows from the top, each pixel red,
// green, blue and alpha, the colours already multiplied by the alpha.
int32_t vi_rml_read_pixels(ViRml* ui, uint8_t* pixels, size_t length, int32_t* hresult);

#ifdef __cplusplus
}
#endif
