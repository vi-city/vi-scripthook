// A Ui's frames laid over the frames of the program it lives in, as that program presents them.
//
// Two threads meet here. The Ui's thread draws each of its frames into one of three textures (Direct3D 11, a
// device of the Ui's own) and names the newest. The program's thread, inside its Present, lays the newest over the
// back buffer with the program's own Direct3D 12 device, which opens the same three textures by their handles.
// Neither waits for the other: the presenting thread skips what it cannot have at once, and the Ui's thread draws
// only into a texture that no frame still on its way to the screen reads.
#pragma once

#include <atomic>
#include <d3d12.h>
#include <d3dcommon.h>
#include <dxgi1_4.h>
#include <mutex>
#include <stdint.h>
#include <unordered_map>
#include <utility>
#include <vector>
#include <wrl/client.h>

struct ViRmlPresented;

class Frames {
public:
	static constexpr int kTextures = 3;

	~Frames();

	// -- The Ui's thread --

	// New textures of this size, by their shared handles, which are taken over. Nothing is shown until one is
	// published.
	void Offer(const HANDLE handles[kTextures]);
	// The textures are no more.
	void Withdraw();
	// A texture nothing reads, to draw the next frame into; -1 when there is none yet.
	int Claim() const;
	// The frame in this texture is whole, and the newest.
	void Publish(int texture);

	// -- The presenting thread --

	// Lays the newest frame over the swap chain's current back buffer, and tells of the swap chain. S_FALSE for a
	// swap chain that is not Direct3D 12's.
	HRESULT Present(IDXGISwapChain* swap_chain, ViRmlPresented* presented);

private:
	// In `published_` and `reading_`: no texture. Otherwise they hold a generation of textures in their upper half
	// and a texture's number in the lower, so one of a generation since replaced is never taken for a present one.
	static constexpr uint64_t kNone = UINT64_MAX;
	static constexpr int kLists = 4;

	struct List {
		Microsoft::WRL::ComPtr<ID3D12CommandAllocator> allocator;
		uint64_t busy_until = 0;
	};

	void Replace(const HANDLE* handles);
	HRESULT Adopt(ID3D12Device* device);
	HRESULT QueueOf(IDXGISwapChain* swap_chain, ID3D12CommandQueue** queue);
	HRESULT Open();
	HRESULT Pipeline(DXGI_FORMAT format, ID3D12PipelineState** pipeline);
	HRESULT Draw(IDXGISwapChain3* swap_chain, ID3D12CommandQueue* queue, const DXGI_SWAP_CHAIN_DESC1& description,
		int texture);
	uint64_t Newest();

	// What the two threads share.
	std::mutex offered_lock_;
	HANDLE offered_[kTextures] = {};
	std::atomic<uint32_t> generation_{0};
	std::atomic<uint64_t> published_{kNone};
	std::atomic<uint64_t> reading_{kNone};
	// The fence's value at the last frame that read each texture, and the value the graphics card has reached.
	std::atomic<uint64_t> last_read_[kTextures] = {};
	std::atomic<uint64_t> completed_{0};

	// The presenting thread's own.
	Microsoft::WRL::ComPtr<ID3DBlob> vertex_shader_;
	Microsoft::WRL::ComPtr<ID3DBlob> pixel_shader_;
	Microsoft::WRL::ComPtr<ID3D12Device> device_;
	// The table of functions every command queue of the device starts with, and where the swap chain followed was
	// found to keep its queue.
	void* queue_functions_ = nullptr;
	IDXGISwapChain* queue_of_ = nullptr;
	size_t queue_at_ = 0;
	Microsoft::WRL::ComPtr<ID3D12CommandQueue> queue_;
	Microsoft::WRL::ComPtr<ID3D12Fence> fence_;
	uint64_t fence_value_ = 0;
	Microsoft::WRL::ComPtr<ID3D12RootSignature> root_signature_;
	std::unordered_map<int, Microsoft::WRL::ComPtr<ID3D12PipelineState>> pipelines_;
	Microsoft::WRL::ComPtr<ID3D12DescriptorHeap> textures_heap_;
	Microsoft::WRL::ComPtr<ID3D12DescriptorHeap> target_heap_;
	Microsoft::WRL::ComPtr<ID3D12GraphicsCommandList> commands_;
	List lists_[kLists];
	Microsoft::WRL::ComPtr<ID3D12Resource> opened_[kTextures];
	uint32_t opened_generation_ = 0;
	// Textures since replaced, each kept until the frames that read it are through.
	std::vector<std::pair<uint64_t, Microsoft::WRL::ComPtr<ID3D12Resource>>> retired_;
};

// Where the two functions that present a swap chain are in this process, for a hook: IDXGISwapChain::Present and
// IDXGISwapChain1::Present1, the same for every swap chain.
HRESULT PresentFunctions(void** present, void** present1);
