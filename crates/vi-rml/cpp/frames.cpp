#include "frames.h"

#include "vi_rml.h"

#include <algorithm>
#include <cstring>
#include <d3d11.h>
#include <d3dcompiler.h>
#include <dxgi1_2.h>

using Microsoft::WRL::ComPtr;

#define RETURN_IF_FAILED(expression)       \
	do                                     \
	{                                      \
		const HRESULT result_ = (expression); \
		if (FAILED(result_))               \
			return result_;                \
	} while (false)

namespace {

// One triangle that covers the screen, and the frame's texture over it. The frame's colours come multiplied by
// its alpha, and are laid over the back buffer so (see the blend of `Pipeline`).
const char kShaders[] = R"(
struct Corner { float4 position : SV_Position; float2 at : TEXCOORD0; };
Corner VSMain(uint number : SV_VertexID)
{
	Corner corner;
	corner.at = float2((number << 1) & 2, number & 2);
	corner.position = float4(corner.at * float2(2, -2) + float2(-1, 1), 0, 1);
	return corner;
}
Texture2D frame : register(t0);
SamplerState smooth : register(s0);
float4 PSMain(Corner corner) : SV_Target { return frame.Sample(smooth, corner.at); }
)";

HRESULT Compile(const char* entry, const char* target, ID3DBlob** code)
{
	return D3DCompile(kShaders, sizeof(kShaders) - 1, nullptr, nullptr, nullptr, entry, target, 0, 0, code, nullptr);
}

D3D12_RESOURCE_BARRIER Transition(ID3D12Resource* resource, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to)
{
	D3D12_RESOURCE_BARRIER barrier{};
	barrier.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
	barrier.Transition.pResource = resource;
	barrier.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
	barrier.Transition.StateBefore = from;
	barrier.Transition.StateAfter = to;
	return barrier;
}

uint64_t Packed(uint32_t generation, int texture)
{
	return (uint64_t(generation) << 32) | uint64_t(texture);
}

// How many bytes from `from` on are memory that can be read, up to `most`.
size_t Readable(const void* from, size_t most)
{
	MEMORY_BASIC_INFORMATION region{};
	if (VirtualQuery(from, &region, sizeof(region)) == 0 || region.State != MEM_COMMIT)
		return 0;
	if (region.Protect & (PAGE_NOACCESS | PAGE_GUARD) || region.Protect == 0)
		return 0;
	const size_t left = size_t(static_cast<const char*>(region.BaseAddress) + region.RegionSize - static_cast<const char*>(from));
	return left < most ? left : most;
}

} // namespace

Frames::~Frames()
{
	Replace(nullptr);
}

void Frames::Replace(const HANDLE* handles)
{
	std::lock_guard<std::mutex> lock(offered_lock_);
	published_ = kNone;
	for (int i = 0; i < kTextures; ++i)
	{
		if (offered_[i])
			CloseHandle(offered_[i]);
		offered_[i] = handles ? handles[i] : nullptr;
		last_read_[i] = 0;
	}
	++generation_;
}

void Frames::Offer(const HANDLE handles[kTextures])
{
	Replace(handles);
}

void Frames::Withdraw()
{
	Replace(nullptr);
}

int Frames::Claim() const
{
	const uint32_t generation = generation_;
	const uint64_t published = published_;
	const uint64_t reading = reading_;
	const uint64_t completed = completed_;
	for (int i = 0; i < kTextures; ++i)
	{
		const uint64_t texture = Packed(generation, i);
		if (texture != published && texture != reading && last_read_[i] <= completed)
			return i;
	}
	return -1;
}

void Frames::Publish(int texture)
{
	published_ = Packed(generation_, texture);
}

// The newest frame, marked as being read before it is looked at again: the Ui's thread then leaves it alone, even
// if it publishes another meanwhile.
uint64_t Frames::Newest()
{
	uint64_t newest;
	do
	{
		newest = published_;
		reading_ = newest;
	} while (published_ != newest);
	return newest;
}

HRESULT Frames::Present(IDXGISwapChain* swap_chain, ViRmlPresented* presented)
{
	ComPtr<ID3D12Device> device;
	if (FAILED(swap_chain->GetDevice(IID_PPV_ARGS(&device))))
		return S_FALSE;
	ComPtr<IDXGISwapChain3> chain;
	RETURN_IF_FAILED(swap_chain->QueryInterface(IID_PPV_ARGS(&chain)));
	DXGI_SWAP_CHAIN_DESC1 description{};
	RETURN_IF_FAILED(chain->GetDesc1(&description));

	const LUID adapter = device->GetAdapterLuid();
	presented->width = int32_t(description.Width);
	presented->height = int32_t(description.Height);
	presented->format = uint32_t(description.Format);
	presented->adapter = (int64_t(adapter.HighPart) << 32) | int64_t(adapter.LowPart);
	presented->drew = 0;

	if (device.Get() != device_.Get())
		RETURN_IF_FAILED(Adopt(device.Get()));
	ComPtr<ID3D12CommandQueue> queue;
	RETURN_IF_FAILED(QueueOf(swap_chain, &queue));
	const uint64_t completed = fence_->GetCompletedValue();
	completed_ = completed;
	retired_.erase(std::remove_if(retired_.begin(), retired_.end(), [&](const auto& kept) { return kept.first <= completed; }),
		retired_.end());
	if (generation_ != opened_generation_)
		RETURN_IF_FAILED(Open());

	const uint64_t newest = Newest();
	const int texture = int(newest & 0xFF);
	HRESULT result = S_OK;
	if (newest != kNone && uint32_t(newest >> 32) == opened_generation_ && opened_[texture])
	{
		result = Draw(chain.Get(), queue.Get(), description, texture);
		presented->drew = result == S_OK ? 1 : 0;
	}
	reading_ = kNone;
	return FAILED(result) ? result : S_OK;
}

HRESULT Frames::Adopt(ID3D12Device* device)
{
	// What was made for the device before is of no use to this one.
	pipelines_.clear();
	retired_.clear();
	for (auto& opened : opened_)
		opened.Reset();
	opened_generation_ = 0;
	commands_.Reset();
	for (auto& list : lists_)
		list = List{};
	fence_value_ = 0;
	completed_ = 0;
	for (auto& read : last_read_)
		read = 0;
	queue_.Reset();
	queue_of_ = nullptr;
	queue_functions_ = nullptr;
	device_ = device;

	// Every command queue of a device is of one class, and so starts with the same table of functions: a queue
	// made here and dropped at once tells which.
	D3D12_COMMAND_QUEUE_DESC direct{};
	direct.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
	ComPtr<ID3D12CommandQueue> like;
	RETURN_IF_FAILED(device->CreateCommandQueue(&direct, IID_PPV_ARGS(&like)));
	queue_functions_ = *reinterpret_cast<void**>(like.Get());

	if (!vertex_shader_)
	{
		RETURN_IF_FAILED(Compile("VSMain", "vs_5_0", &vertex_shader_));
		RETURN_IF_FAILED(Compile("PSMain", "ps_5_0", &pixel_shader_));
	}
	RETURN_IF_FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence_)));

	D3D12_DESCRIPTOR_RANGE range{};
	range.RangeType = D3D12_DESCRIPTOR_RANGE_TYPE_SRV;
	range.NumDescriptors = 1;
	D3D12_ROOT_PARAMETER table{};
	table.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
	table.DescriptorTable.NumDescriptorRanges = 1;
	table.DescriptorTable.pDescriptorRanges = &range;
	table.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
	D3D12_STATIC_SAMPLER_DESC sampler{};
	sampler.Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
	sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
	sampler.MaxLOD = D3D12_FLOAT32_MAX;
	sampler.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
	D3D12_ROOT_SIGNATURE_DESC signature{};
	signature.NumParameters = 1;
	signature.pParameters = &table;
	signature.NumStaticSamplers = 1;
	signature.pStaticSamplers = &sampler;
	ComPtr<ID3DBlob> serialized;
	RETURN_IF_FAILED(D3D12SerializeRootSignature(&signature, D3D_ROOT_SIGNATURE_VERSION_1, &serialized, nullptr));
	RETURN_IF_FAILED(device->CreateRootSignature(0, serialized->GetBufferPointer(), serialized->GetBufferSize(),
		IID_PPV_ARGS(&root_signature_)));

	D3D12_DESCRIPTOR_HEAP_DESC textures{};
	textures.Type = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
	textures.NumDescriptors = kTextures;
	textures.Flags = D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
	RETURN_IF_FAILED(device->CreateDescriptorHeap(&textures, IID_PPV_ARGS(&textures_heap_)));
	D3D12_DESCRIPTOR_HEAP_DESC target{};
	target.Type = D3D12_DESCRIPTOR_HEAP_TYPE_RTV;
	target.NumDescriptors = 1;
	RETURN_IF_FAILED(device->CreateDescriptorHeap(&target, IID_PPV_ARGS(&target_heap_)));

	for (auto& list : lists_)
		RETURN_IF_FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&list.allocator)));
	RETURN_IF_FAILED(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, lists_[0].allocator.Get(), nullptr,
		IID_PPV_ARGS(&commands_)));
	// A list is made open, and `Draw` opens it anew for every frame.
	return commands_->Close();
}

// The queue a swap chain presents with, on which alone a frame may be drawn over before it is shown.
//
// DXGI has no function that tells it: a swap chain gives back the device, not the queue it was made for. But it
// keeps the queue, as every swap chain must to present, so its own memory is searched for a pointer to an object
// that starts as command queues do, and what is found is then asked, as any COM object may be, whether it is a
// queue of this device. Seen at 0x140 from the swap chain's start in Windows 11's DXGI; the place is looked for,
// not assumed, and looked at again before every frame.
HRESULT Frames::QueueOf(IDXGISwapChain* swap_chain, ID3D12CommandQueue** queue)
{
	void* const* const slots = reinterpret_cast<void* const*>(swap_chain);
	if (queue_ && queue_of_ == swap_chain && slots[queue_at_] == queue_.Get())
	{
		*queue = queue_.Get();
		(*queue)->AddRef();
		return S_OK;
	}
	queue_.Reset();
	queue_of_ = nullptr;

	const size_t count = Readable(swap_chain, 0x1000) / sizeof(void*);
	for (size_t at = 0; at < count; ++at)
	{
		void* const candidate = slots[at];
		if (uintptr_t(candidate) % alignof(void*) != 0 || Readable(candidate, sizeof(void*)) < sizeof(void*))
			continue;
		if (*static_cast<void**>(candidate) != queue_functions_)
			continue;
		ComPtr<ID3D12CommandQueue> found;
		ComPtr<ID3D12Device> its_device;
		if (FAILED(static_cast<IUnknown*>(candidate)->QueryInterface(IID_PPV_ARGS(&found))) ||
			FAILED(found->GetDevice(IID_PPV_ARGS(&its_device))) || its_device.Get() != device_.Get() ||
			found->GetDesc().Type != D3D12_COMMAND_LIST_TYPE_DIRECT)
			continue;
		queue_ = found;
		queue_of_ = swap_chain;
		queue_at_ = at;
		*queue = found.Detach();
		return S_OK;
	}
	return E_NOINTERFACE;
}

// Opens the textures the Ui's thread offered last. Left for the next frame when that thread is at them just now.
HRESULT Frames::Open()
{
	std::unique_lock<std::mutex> lock(offered_lock_, std::try_to_lock);
	if (!lock.owns_lock())
		return S_OK;
	const UINT step = device_->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
	HRESULT result = S_OK;
	for (int i = 0; i < kTextures; ++i)
	{
		if (opened_[i])
			retired_.emplace_back(fence_value_, std::move(opened_[i]));
		opened_[i].Reset();
		if (!offered_[i])
			continue;
		const HRESULT opened = device_->OpenSharedHandle(offered_[i], IID_PPV_ARGS(&opened_[i]));
		if (FAILED(opened))
		{
			result = opened;
			continue;
		}
		D3D12_CPU_DESCRIPTOR_HANDLE view = textures_heap_->GetCPUDescriptorHandleForHeapStart();
		view.ptr += SIZE_T(step) * SIZE_T(i);
		device_->CreateShaderResourceView(opened_[i].Get(), nullptr, view);
	}
	opened_generation_ = generation_;
	return result;
}

HRESULT Frames::Pipeline(DXGI_FORMAT format, ID3D12PipelineState** pipeline)
{
	ComPtr<ID3D12PipelineState>& made = pipelines_[int(format)];
	if (!made)
	{
		D3D12_GRAPHICS_PIPELINE_STATE_DESC description{};
		description.pRootSignature = root_signature_.Get();
		description.VS = {vertex_shader_->GetBufferPointer(), vertex_shader_->GetBufferSize()};
		description.PS = {pixel_shader_->GetBufferPointer(), pixel_shader_->GetBufferSize()};
		// Over what is there: the frame's colours as they are, and of the back buffer what the frame lets through.
		D3D12_RENDER_TARGET_BLEND_DESC& blend = description.BlendState.RenderTarget[0];
		blend.BlendEnable = TRUE;
		blend.SrcBlend = blend.SrcBlendAlpha = D3D12_BLEND_ONE;
		blend.DestBlend = blend.DestBlendAlpha = D3D12_BLEND_INV_SRC_ALPHA;
		blend.BlendOp = blend.BlendOpAlpha = D3D12_BLEND_OP_ADD;
		blend.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
		description.SampleMask = UINT_MAX;
		description.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
		description.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
		description.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
		description.NumRenderTargets = 1;
		description.RTVFormats[0] = format;
		description.SampleDesc.Count = 1;
		RETURN_IF_FAILED(device_->CreateGraphicsPipelineState(&description, IID_PPV_ARGS(&made)));
	}
	*pipeline = made.Get();
	return S_OK;
}

// S_FALSE when every command list is still on its way through the graphics card: this frame goes without.
HRESULT Frames::Draw(IDXGISwapChain3* swap_chain, ID3D12CommandQueue* queue, const DXGI_SWAP_CHAIN_DESC1& description,
	int texture)
{
	List* list = nullptr;
	for (auto& candidate : lists_)
	{
		if (candidate.busy_until <= completed_)
		{
			list = &candidate;
			break;
		}
	}
	if (!list)
		return S_FALSE;

	ID3D12PipelineState* pipeline = nullptr;
	RETURN_IF_FAILED(Pipeline(description.Format, &pipeline));
	// The back buffer is held for this call only: a swap chain cannot be resized while anything holds one.
	ComPtr<ID3D12Resource> back_buffer;
	RETURN_IF_FAILED(swap_chain->GetBuffer(swap_chain->GetCurrentBackBufferIndex(), IID_PPV_ARGS(&back_buffer)));
	const D3D12_CPU_DESCRIPTOR_HANDLE target = target_heap_->GetCPUDescriptorHandleForHeapStart();
	D3D12_RENDER_TARGET_VIEW_DESC view{};
	view.Format = description.Format;
	view.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2D;
	device_->CreateRenderTargetView(back_buffer.Get(), &view, target);

	RETURN_IF_FAILED(list->allocator->Reset());
	RETURN_IF_FAILED(commands_->Reset(list->allocator.Get(), pipeline));
	D3D12_RESOURCE_BARRIER barriers[2] = {
		Transition(back_buffer.Get(), D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET),
		Transition(opened_[texture].Get(), D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
	};
	commands_->ResourceBarrier(2, barriers);

	const D3D12_VIEWPORT viewport = {0.0f, 0.0f, float(description.Width), float(description.Height), 0.0f, 1.0f};
	const D3D12_RECT all = {0, 0, LONG(description.Width), LONG(description.Height)};
	commands_->RSSetViewports(1, &viewport);
	commands_->RSSetScissorRects(1, &all);
	commands_->OMSetRenderTargets(1, &target, FALSE, nullptr);
	commands_->SetGraphicsRootSignature(root_signature_.Get());
	ID3D12DescriptorHeap* heaps[] = {textures_heap_.Get()};
	commands_->SetDescriptorHeaps(1, heaps);
	D3D12_GPU_DESCRIPTOR_HANDLE frame = textures_heap_->GetGPUDescriptorHandleForHeapStart();
	frame.ptr += UINT64(device_->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)) * UINT64(texture);
	commands_->SetGraphicsRootDescriptorTable(0, frame);
	commands_->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
	commands_->DrawInstanced(3, 1, 0, 0);

	std::swap(barriers[0].Transition.StateBefore, barriers[0].Transition.StateAfter);
	std::swap(barriers[1].Transition.StateBefore, barriers[1].Transition.StateAfter);
	commands_->ResourceBarrier(2, barriers);
	RETURN_IF_FAILED(commands_->Close());

	ID3D12CommandList* const lists[] = {commands_.Get()};
	queue->ExecuteCommandLists(1, lists);
	++fence_value_;
	RETURN_IF_FAILED(queue->Signal(fence_.Get(), fence_value_));
	list->busy_until = fence_value_;
	last_read_[texture] = fence_value_;
	return S_OK;
}

HRESULT PresentFunctions(void** present, void** present1)
{
	// A swap chain of the smallest kind there is, made for nothing but its table of functions: one that needs no
	// window, on a device that needs no graphics card.
	ComPtr<ID3D11Device> device;
	RETURN_IF_FAILED(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_WARP, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0,
		D3D11_SDK_VERSION, &device, nullptr, nullptr));
	ComPtr<IDXGIDevice> dxgi_device;
	RETURN_IF_FAILED(device.As(&dxgi_device));
	ComPtr<IDXGIAdapter> adapter;
	RETURN_IF_FAILED(dxgi_device->GetAdapter(&adapter));
	ComPtr<IDXGIFactory2> factory;
	RETURN_IF_FAILED(adapter->GetParent(IID_PPV_ARGS(&factory)));

	DXGI_SWAP_CHAIN_DESC1 description{};
	description.Width = 16;
	description.Height = 16;
	description.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
	description.SampleDesc.Count = 1;
	description.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
	description.BufferCount = 2;
	description.Scaling = DXGI_SCALING_STRETCH;
	description.SwapEffect = DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL;
	description.AlphaMode = DXGI_ALPHA_MODE_PREMULTIPLIED;
	ComPtr<IDXGISwapChain1> swap_chain;
	RETURN_IF_FAILED(factory->CreateSwapChainForComposition(device.Get(), &description, nullptr, &swap_chain));

	// By the order of the interfaces' declarations: Present is the ninth function of IDXGISwapChain, Present1 the
	// twenty-third of IDXGISwapChain1.
	void** const functions = *reinterpret_cast<void***>(swap_chain.Get());
	*present = functions[8];
	*present1 = functions[22];
	return S_OK;
}
