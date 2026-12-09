// What RmlUi's renderer draws on: a DirectX 11 device, and one of three things. A texture kept in memory; the swap
// chain of a window, composed by Windows over what is behind the window (DirectComposition), pixel by pixel; or
// the textures of `Frames`, which another device lays over a program's own frames.
#pragma once

#include "frames.h"

#include <d3d11.h>
#include <dcomp.h>
#include <dxgi1_3.h>
#include <stdint.h>
#include <wrl/client.h>

class Surface {
public:
	~Surface();

	HRESULT Create(HWND window, int width, int height, bool software);
	// Draws for `frames`, on the graphics card of this number (a LUID), which is the one that reads the textures.
	HRESULT CreateShared(Frames* frames, int64_t adapter, int width, int height);
	HRESULT Resize(int width, int height);
	// Before a frame is drawn. False when the frame has nowhere to go yet: every texture of `Frames` is being read.
	bool Begin();
	// Shows the frame drawn on `Target()`: in the window, or to `Frames` once the graphics card is through with it.
	// Nothing to do for a texture in memory.
	HRESULT Present();
	// Copies the frame out as RGBA, rows from the top. Only without a window.
	HRESULT Read(uint8_t* pixels, size_t length);

	ID3D11Device* Device() const { return device_.Get(); }
	ID3D11DeviceContext* Context() const { return context_.Get(); }
	ID3D11RenderTargetView* Target() const { return target_.Get(); }
	int Width() const { return width_; }
	int Height() const { return height_; }

private:
	HRESULT CreateTexture();
	HRESULT CreateSwapChain(HWND window);
	HRESULT CreateSharedTextures();
	HRESULT TargetOfSwapChain();

	Microsoft::WRL::ComPtr<ID3D11Device> device_;
	Microsoft::WRL::ComPtr<ID3D11DeviceContext> context_;
	Microsoft::WRL::ComPtr<ID3D11Texture2D> texture_;
	Microsoft::WRL::ComPtr<IDXGISwapChain1> swap_chain_;
	Microsoft::WRL::ComPtr<IDCompositionDevice> composition_;
	Microsoft::WRL::ComPtr<IDCompositionTarget> composition_target_;
	Microsoft::WRL::ComPtr<IDCompositionVisual> visual_;
	Microsoft::WRL::ComPtr<ID3D11RenderTargetView> target_;
	Frames* frames_ = nullptr;
	Microsoft::WRL::ComPtr<ID3D11RenderTargetView> shared_[Frames::kTextures];
	Microsoft::WRL::ComPtr<ID3D11Query> drawn_;
	int drawing_ = -1;
	int width_ = 0;
	int height_ = 0;
};
