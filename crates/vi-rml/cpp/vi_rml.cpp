#include "vi_rml.h"

#include "RmlUi_Renderer_DX11.h"
#include "surface.h"

#include <RmlUi/Core.h>
#include <atomic>
#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <windows.h>

namespace {

// RmlUi keeps its interfaces and its contexts in the process: a second instance would take over the first one's.
std::atomic<bool> g_live{false};

Rml::String Text(const char* text, size_t length)
{
	return text ? Rml::String(text, length) : Rml::String();
}

std::wstring Wide(const Rml::String& text)
{
	const int length = MultiByteToWideChar(CP_UTF8, 0, text.data(), int(text.size()), nullptr, 0);
	std::wstring wide(size_t(length), L'\0');
	MultiByteToWideChar(CP_UTF8, 0, text.data(), int(text.size()), wide.data(), length);
	return wide;
}

class System final : public Rml::SystemInterface {
public:
	ViRmlLog log = nullptr;
	void* log_user = nullptr;

	// True tells RmlUi to go on: false would stop the program at a failed assertion, for a debugger.
	bool LogMessage(Rml::Log::Type type, const Rml::String& message) override
	{
		if (log)
			log(log_user, int(type), message.data(), message.size());
		return true;
	}
};

// RmlUi's own opens a file by a name in the system's code page, which loses every character outside it.
class Files final : public Rml::FileInterface {
public:
	Rml::FileHandle Open(const Rml::String& path) override
	{
		FILE* file = nullptr;
		if (_wfopen_s(&file, Wide(path).c_str(), L"rb") != 0)
			return 0;
		return Rml::FileHandle(file);
	}
	void Close(Rml::FileHandle file) override { fclose(static_cast<FILE*>(reinterpret_cast<void*>(file))); }
	size_t Read(void* buffer, size_t size, Rml::FileHandle file) override
	{
		return fread(buffer, 1, size, static_cast<FILE*>(reinterpret_cast<void*>(file)));
	}
	bool Seek(Rml::FileHandle file, long offset, int origin) override
	{
		return fseek(static_cast<FILE*>(reinterpret_cast<void*>(file)), offset, origin) == 0;
	}
	size_t Tell(Rml::FileHandle file) override { return size_t(ftell(static_cast<FILE*>(reinterpret_cast<void*>(file)))); }
};

// Nothing C++ throws may reach Rust.
template <typename Body>
int32_t Guarded(Body&& body) noexcept
{
	try
	{
		return body();
	}
	catch (...)
	{
		return VI_RML_REFUSED;
	}
}

} // namespace

struct ViRmlFrames {
	Frames frames;
};

struct ViRml {
	System system;
	Files files;
	Surface surface;
	std::optional<RenderInterface_DX11> renderer;
	Rml::Context* context = nullptr;
	std::unordered_map<uint32_t, Rml::ElementDocument*> documents;
	uint32_t last_document = 0;

	~ViRml()
	{
		// RmlUi gives its textures and geometry back to the renderer as it shuts down: the renderer outlives it.
		if (context)
			Rml::Shutdown();
		renderer.reset();
		g_live = false;
	}

	Rml::ElementDocument* Document(uint32_t number) const
	{
		const auto found = documents.find(number);
		return found == documents.end() ? nullptr : found->second;
	}

	Rml::Element* Element(uint32_t document, const char* id, size_t id_length) const
	{
		Rml::ElementDocument* in = Document(document);
		return in ? in->GetElementById(Text(id, id_length)) : nullptr;
	}

	int32_t Keep(Rml::ElementDocument* loaded, uint32_t* number)
	{
		if (!loaded)
			return VI_RML_REFUSED;
		loaded->Show();
		documents.emplace(++last_document, loaded);
		*number = last_document;
		return VI_RML_OK;
	}
};

int32_t vi_rml_create(const ViRmlOptions* options, ViRml** out, int32_t* hresult)
{
	return Guarded([&]() -> int32_t {
		if (!options || !out || !hresult || options->width <= 0 || options->height <= 0)
			return VI_RML_ARGUMENT;
		if (g_live.exchange(true))
			return VI_RML_BUSY;

		auto ui = std::unique_ptr<ViRml>(new ViRml());
		ui->system.log = options->log;
		ui->system.log_user = options->log_user;
		*hresult = options->frames
			? ui->surface.CreateShared(&options->frames->frames, options->adapter, options->width, options->height)
			: ui->surface.Create(static_cast<HWND>(options->window), options->width, options->height, options->software != 0);
		if (FAILED(*hresult))
			return VI_RML_GRAPHICS;

		ui->renderer.emplace(ui->surface.Device());
		ui->renderer->SetViewport(options->width, options->height);
		Rml::SetSystemInterface(&ui->system);
		Rml::SetFileInterface(&ui->files);
		Rml::SetRenderInterface(&*ui->renderer);
		if (!Rml::Initialise())
			return VI_RML_REFUSED;
		ui->context = Rml::CreateContext("vi_rml", Rml::Vector2i(options->width, options->height));
		if (!ui->context)
		{
			Rml::Shutdown();
			return VI_RML_REFUSED;
		}
		*out = ui.release();
		return VI_RML_OK;
	});
}

void vi_rml_destroy(ViRml* ui)
{
	Guarded([&]() -> int32_t {
		delete ui;
		return VI_RML_OK;
	});
}

int32_t vi_rml_resize(ViRml* ui, int32_t width, int32_t height, int32_t* hresult)
{
	return Guarded([&]() -> int32_t {
		if (!ui || !hresult || width <= 0 || height <= 0)
			return VI_RML_ARGUMENT;
		*hresult = ui->surface.Resize(width, height);
		if (FAILED(*hresult))
			return VI_RML_GRAPHICS;
		ui->renderer->SetViewport(width, height);
		ui->context->SetDimensions(Rml::Vector2i(width, height));
		return VI_RML_OK;
	});
}

int32_t vi_rml_load_font(ViRml* ui, const char* path, size_t path_length, int32_t fallback)
{
	return Guarded([&]() -> int32_t {
		if (!ui)
			return VI_RML_ARGUMENT;
		return Rml::LoadFontFace(Text(path, path_length), fallback != 0) ? VI_RML_OK : VI_RML_REFUSED;
	});
}

int32_t vi_rml_load_document(ViRml* ui, const char* path, size_t path_length, uint32_t* document)
{
	return Guarded([&]() -> int32_t {
		if (!ui || !document)
			return VI_RML_ARGUMENT;
		return ui->Keep(ui->context->LoadDocument(Text(path, path_length)), document);
	});
}

int32_t vi_rml_load_document_text(ViRml* ui, const char* rml, size_t rml_length, const char* url, size_t url_length,
	uint32_t* document)
{
	return Guarded([&]() -> int32_t {
		if (!ui || !document)
			return VI_RML_ARGUMENT;
		return ui->Keep(ui->context->LoadDocumentFromMemory(Text(rml, rml_length), Text(url, url_length)), document);
	});
}

int32_t vi_rml_close_document(ViRml* ui, uint32_t document)
{
	return Guarded([&]() -> int32_t {
		if (!ui)
			return VI_RML_ARGUMENT;
		Rml::ElementDocument* closed = ui->Document(document);
		if (!closed)
			return VI_RML_NOT_FOUND;
		closed->Close();
		ui->documents.erase(document);
		return VI_RML_OK;
	});
}

int32_t vi_rml_show_document(ViRml* ui, uint32_t document, int32_t visible)
{
	return Guarded([&]() -> int32_t {
		if (!ui)
			return VI_RML_ARGUMENT;
		Rml::ElementDocument* shown = ui->Document(document);
		if (!shown)
			return VI_RML_NOT_FOUND;
		if (visible != 0)
			shown->Show();
		else
			shown->Hide();
		return VI_RML_OK;
	});
}

int32_t vi_rml_set_inner_rml(ViRml* ui, uint32_t document, const char* id, size_t id_length, const char* rml,
	size_t rml_length)
{
	return Guarded([&]() -> int32_t {
		if (!ui)
			return VI_RML_ARGUMENT;
		Rml::Element* element = ui->Element(document, id, id_length);
		if (!element)
			return VI_RML_NOT_FOUND;
		element->SetInnerRML(Text(rml, rml_length));
		return VI_RML_OK;
	});
}

int32_t vi_rml_set_class(ViRml* ui, uint32_t document, const char* id, size_t id_length, const char* name,
	size_t name_length, int32_t on)
{
	return Guarded([&]() -> int32_t {
		if (!ui)
			return VI_RML_ARGUMENT;
		Rml::Element* element = ui->Element(document, id, id_length);
		if (!element)
			return VI_RML_NOT_FOUND;
		element->SetClass(Text(name, name_length), on != 0);
		return VI_RML_OK;
	});
}

int32_t vi_rml_set_property(ViRml* ui, uint32_t document, const char* id, size_t id_length, const char* name,
	size_t name_length, const char* value, size_t value_length)
{
	return Guarded([&]() -> int32_t {
		if (!ui)
			return VI_RML_ARGUMENT;
		Rml::Element* element = ui->Element(document, id, id_length);
		if (!element)
			return VI_RML_NOT_FOUND;
		return element->SetProperty(Text(name, name_length), Text(value, value_length)) ? VI_RML_OK : VI_RML_REFUSED;
	});
}

int32_t vi_rml_render(ViRml* ui, double* next_update, int32_t* hresult)
{
	return Guarded([&]() -> int32_t {
		if (!ui || !next_update || !hresult)
			return VI_RML_ARGUMENT;
		if (!ui->surface.Begin())
			return VI_RML_LATER;
		ui->context->Update();

		// Nothing where no element is: the renderer lays its frame over this with the colours multiplied by alpha.
		const float nothing[4] = {0.0f, 0.0f, 0.0f, 0.0f};
		ui->surface.Context()->ClearRenderTargetView(ui->surface.Target(), nothing);
		ui->renderer->BeginFrame();
		ui->context->Render();
		ui->renderer->EndFrame(ui->surface.Target());

		*next_update = ui->context->GetNextUpdateDelay();
		*hresult = ui->surface.Present();
		return FAILED(*hresult) ? VI_RML_GRAPHICS : VI_RML_OK;
	});
}

int32_t vi_rml_read_pixels(ViRml* ui, uint8_t* pixels, size_t length, int32_t* hresult)
{
	return Guarded([&]() -> int32_t {
		if (!ui || !pixels || !hresult)
			return VI_RML_ARGUMENT;
		*hresult = ui->surface.Read(pixels, length);
		if (*hresult == E_INVALIDARG)
			return VI_RML_ARGUMENT;
		return FAILED(*hresult) ? VI_RML_GRAPHICS : VI_RML_OK;
	});
}

ViRmlFrames* vi_rml_frames_create(void)
{
	try
	{
		return new ViRmlFrames();
	}
	catch (...)
	{
		return nullptr;
	}
}

void vi_rml_frames_destroy(ViRmlFrames* frames)
{
	Guarded([&]() -> int32_t {
		delete frames;
		return VI_RML_OK;
	});
}

int32_t vi_rml_frames_present(ViRmlFrames* frames, void* swap_chain, ViRmlPresented* presented, int32_t* hresult)
{
	return Guarded([&]() -> int32_t {
		if (!frames || !swap_chain || !presented || !hresult)
			return VI_RML_ARGUMENT;
		*hresult = frames->frames.Present(static_cast<IDXGISwapChain*>(swap_chain), presented);
		if (*hresult == S_FALSE)
			return VI_RML_FOREIGN;
		return FAILED(*hresult) ? VI_RML_GRAPHICS : VI_RML_OK;
	});
}

int32_t vi_rml_present_functions(void** present, void** present1, int32_t* hresult)
{
	return Guarded([&]() -> int32_t {
		if (!present || !present1 || !hresult)
			return VI_RML_ARGUMENT;
		*hresult = PresentFunctions(present, present1);
		return FAILED(*hresult) ? VI_RML_GRAPHICS : VI_RML_OK;
	});
}