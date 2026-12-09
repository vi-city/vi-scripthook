#include "surface.h"

#include <cstring>
#include <dxgi1_2.h>

using Microsoft::WRL::ComPtr;

namespace {
const D3D_FEATURE_LEVEL kLevels[] = {D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0};
// The swap chain of a composed window is BGRA, which a device draws to only when asked for at its creation.
const UINT kDeviceFlags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
} // namespace

#define RETURN_IF_FAILED(expression)       \
	do                                     \
	{                                      \
		const HRESULT result_ = (expression); \
		if (FAILED(result_))               \
			return result_;                \
	} while (false)

HRESULT Surface::Create(HWND window, int width, int height, bool software)
{
	width_ = width;
	height_ = height;

	const auto create = [&](D3D_DRIVER_TYPE driver) {
		return D3D11CreateDevice(nullptr, driver, nullptr, kDeviceFlags, kLevels, ARRAYSIZE(kLevels), D3D11_SDK_VERSION,
			device_.ReleaseAndGetAddressOf(), nullptr, context_.ReleaseAndGetAddressOf());
	};
	HRESULT result = create(software ? D3D_DRIVER_TYPE_WARP : D3D_DRIVER_TYPE_HARDWARE);
	if (result == DXGI_ERROR_UNSUPPORTED && !software)
		result = create(D3D_DRIVER_TYPE_WARP);
	RETURN_IF_FAILED(result);

	return window ? CreateSwapChain(window) : CreateTexture();
}

Surface::~Surface()
{
	if (frames_)
		frames_->Withdraw();
}

HRESULT Surface::CreateShared(Frames* frames, int64_t adapter, int width, int height)
{
	width_ = width;
	height_ = height;

	// Textures are shared between the devices of one graphics card only.
	ComPtr<IDXGIFactory1> factory;
	RETURN_IF_FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
	ComPtr<IDXGIAdapter1> card;
	for (UINT i = 0;; ++i)
	{
		RETURN_IF_FAILED(factory->EnumAdapters1(i, card.ReleaseAndGetAddressOf()));
		DXGI_ADAPTER_DESC1 description{};
		RETURN_IF_FAILED(card->GetDesc1(&description));
		const LUID number = description.AdapterLuid;
		if (((int64_t(number.HighPart) << 32) | int64_t(number.LowPart)) == adapter)
			break;
	}
	RETURN_IF_FAILED(D3D11CreateDevice(card.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, kDeviceFlags, kLevels, ARRAYSIZE(kLevels),
		D3D11_SDK_VERSION, &device_, nullptr, &context_));
	// The program this draws for keeps the card busy with its own frames. A frame of the Ui's is small, and late is
	// worse than never: it goes ahead of the queue. A card or a driver that has no say in it leaves it as it is.
	ComPtr<IDXGIDevice1> scheduled;
	if (SUCCEEDED(device_.As(&scheduled)))
	{
		scheduled->SetGPUThreadPriority(7);
		scheduled->SetMaximumFrameLatency(1);
	}
	D3D11_QUERY_DESC query{};
	query.Query = D3D11_QUERY_EVENT;
	RETURN_IF_FAILED(device_->CreateQuery(&query, &drawn_));

	frames_ = frames;
	return CreateSharedTextures();
}

HRESULT Surface::CreateSharedTextures()
{
	D3D11_TEXTURE2D_DESC description{};
	description.Width = UINT(width_);
	description.Height = UINT(height_);
	description.MipLevels = 1;
	description.ArraySize = 1;
	description.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
	description.SampleDesc.Count = 1;
	description.Usage = D3D11_USAGE_DEFAULT;
	description.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
	description.MiscFlags = D3D11_RESOURCE_MISC_SHARED | D3D11_RESOURCE_MISC_SHARED_NTHANDLE;

	drawing_ = -1;
	HANDLE handles[Frames::kTextures] = {};
	HRESULT result = S_OK;
	for (int i = 0; i < Frames::kTextures && SUCCEEDED(result); ++i)
	{
		ComPtr<ID3D11Texture2D> texture;
		ComPtr<IDXGIResource1> shared;
		result = device_->CreateTexture2D(&description, nullptr, &texture);
		if (SUCCEEDED(result))
			result = device_->CreateRenderTargetView(texture.Get(), nullptr, shared_[i].ReleaseAndGetAddressOf());
		if (SUCCEEDED(result))
			result = texture.As(&shared);
		if (SUCCEEDED(result))
			result = shared->CreateSharedHandle(nullptr, DXGI_SHARED_RESOURCE_READ, nullptr, &handles[i]);
	}
	if (FAILED(result))
	{
		for (HANDLE handle : handles)
		{
			if (handle)
				CloseHandle(handle);
		}
		frames_->Withdraw();
		return result;
	}
	frames_->Offer(handles);
	return S_OK;
}

bool Surface::Begin()
{
	if (!frames_)
		return true;
	drawing_ = frames_->Claim();
	if (drawing_ < 0)
		return false;
	target_ = shared_[drawing_];
	return true;
}

HRESULT Surface::CreateTexture()
{
	D3D11_TEXTURE2D_DESC description{};
	description.Width = UINT(width_);
	description.Height = UINT(height_);
	description.MipLevels = 1;
	description.ArraySize = 1;
	description.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
	description.SampleDesc.Count = 1;
	description.Usage = D3D11_USAGE_DEFAULT;
	description.BindFlags = D3D11_BIND_RENDER_TARGET;
	RETURN_IF_FAILED(device_->CreateTexture2D(&description, nullptr, texture_.ReleaseAndGetAddressOf()));
	return device_->CreateRenderTargetView(texture_.Get(), nullptr, target_.ReleaseAndGetAddressOf());
}

HRESULT Surface::CreateSwapChain(HWND window)
{
	ComPtr<IDXGIDevice> dxgi_device;
	RETURN_IF_FAILED(device_.As(&dxgi_device));
	ComPtr<IDXGIAdapter> adapter;
	RETURN_IF_FAILED(dxgi_device->GetAdapter(&adapter));
	ComPtr<IDXGIFactory2> factory;
	RETURN_IF_FAILED(adapter->GetParent(IID_PPV_ARGS(&factory)));

	DXGI_SWAP_CHAIN_DESC1 description{};
	description.Width = UINT(width_);
	description.Height = UINT(height_);
	description.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
	description.SampleDesc.Count = 1;
	description.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
	description.BufferCount = 2;
	description.Scaling = DXGI_SCALING_STRETCH;
	description.SwapEffect = DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL;
	// The frames carry their own transparency, colours multiplied by it: what RmlUi's renderer draws.
	description.AlphaMode = DXGI_ALPHA_MODE_PREMULTIPLIED;
	RETURN_IF_FAILED(factory->CreateSwapChainForComposition(device_.Get(), &description, nullptr, &swap_chain_));

	RETURN_IF_FAILED(DCompositionCreateDevice(dxgi_device.Get(), IID_PPV_ARGS(&composition_)));
	RETURN_IF_FAILED(composition_->CreateTargetForHwnd(window, TRUE, &composition_target_));
	RETURN_IF_FAILED(composition_->CreateVisual(&visual_));
	RETURN_IF_FAILED(visual_->SetContent(swap_chain_.Get()));
	RETURN_IF_FAILED(composition_target_->SetRoot(visual_.Get()));
	RETURN_IF_FAILED(composition_->Commit());

	return TargetOfSwapChain();
}

HRESULT Surface::TargetOfSwapChain()
{
	ComPtr<ID3D11Texture2D> back_buffer;
	RETURN_IF_FAILED(swap_chain_->GetBuffer(0, IID_PPV_ARGS(&back_buffer)));
	return device_->CreateRenderTargetView(back_buffer.Get(), nullptr, target_.ReleaseAndGetAddressOf());
}

HRESULT Surface::Resize(int width, int height)
{
	if (width == width_ && height == height_)
		return S_OK;
	width_ = width;
	height_ = height;
	// A swap chain's buffers are resized only once nothing holds them.
	context_->OMSetRenderTargets(0, nullptr, nullptr);
	target_.Reset();
	if (frames_)
		return CreateSharedTextures();
	if (!swap_chain_)
		return CreateTexture();
	RETURN_IF_FAILED(swap_chain_->ResizeBuffers(0, UINT(width), UINT(height), DXGI_FORMAT_UNKNOWN, 0));
	return TargetOfSwapChain();
}

HRESULT Surface::Present()
{
	if (swap_chain_)
		return swap_chain_->Present(1, 0);
	if (!frames_ || drawing_ < 0)
		return S_OK;

	// The other device reads the texture whenever it likes: the frame is named only once it is all there. A card
	// that takes longer than a frame could ever take has stopped, and its frame is not shown.
	context_->End(drawn_.Get());
	context_->Flush();
	const ULONGLONG began = GetTickCount64();
	BOOL done = FALSE;
	while (context_->GetData(drawn_.Get(), &done, sizeof(done), 0) != S_OK || !done)
	{
		if (GetTickCount64() - began > 1000)
			return DXGI_ERROR_WAIT_TIMEOUT;
		SwitchToThread();
	}
	frames_->Publish(drawing_);
	drawing_ = -1;
	return S_OK;
}

HRESULT Surface::Read(uint8_t* pixels, size_t length)
{
	if (!texture_ || length != size_t(width_) * size_t(height_) * 4)
		return E_INVALIDARG;

	D3D11_TEXTURE2D_DESC description{};
	texture_->GetDesc(&description);
	description.Usage = D3D11_USAGE_STAGING;
	description.BindFlags = 0;
	description.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
	ComPtr<ID3D11Texture2D> copy;
	RETURN_IF_FAILED(device_->CreateTexture2D(&description, nullptr, &copy));
	context_->CopyResource(copy.Get(), texture_.Get());

	D3D11_MAPPED_SUBRESOURCE mapped{};
	RETURN_IF_FAILED(context_->Map(copy.Get(), 0, D3D11_MAP_READ, 0, &mapped));
	const size_t row = size_t(width_) * 4;
	for (int y = 0; y < height_; ++y)
		std::memcpy(pixels + row * size_t(y), static_cast<const uint8_t*>(mapped.pData) + size_t(mapped.RowPitch) * size_t(y), row);
	context_->Unmap(copy.Get(), 0);
	return S_OK;
}
