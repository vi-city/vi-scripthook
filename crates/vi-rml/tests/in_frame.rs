//! A Ui laid over frames this test presents itself: a Direct3D 12 swap chain on a window that is never shown,
//! each frame cleared to blue, presented through the hooked `Present`, and read back.
//!
//! One test, since the hook is for the life of the process. It needs a graphics card that Direct3D 12 and
//! Direct3D 11 both draw with: the Ui's frames reach the swap chain's device as textures the two share.
#![allow(unsafe_code)] // Direct3D 12 by hand: the swap chain the Ui is laid over is made here

use std::{mem::ManuallyDrop, thread, time::Duration};

use vi_rml::{InFrame, InFrameError};
use windows::{
  Win32::{
    Foundation::{HANDLE, HWND},
    Graphics::{
      Direct3D::D3D_FEATURE_LEVEL_11_0,
      Direct3D12::{
        D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_CPU_DESCRIPTOR_HANDLE,
        D3D12_DESCRIPTOR_HEAP_DESC, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE,
        D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_READBACK, D3D12_PLACED_SUBRESOURCE_FOOTPRINT, D3D12_RESOURCE_BARRIER,
        D3D12_RESOURCE_BARRIER_0, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, D3D12_RESOURCE_BARRIER_FLAG_NONE,
        D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER,
        D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_PRESENT,
        D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES, D3D12_RESOURCE_TRANSITION_BARRIER,
        D3D12_TEXTURE_COPY_LOCATION, D3D12_TEXTURE_COPY_LOCATION_0, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12CreateDevice,
        ID3D12CommandAllocator, ID3D12CommandQueue, ID3D12DescriptorHeap, ID3D12Device, ID3D12Fence,
        ID3D12GraphicsCommandList, ID3D12Resource,
      },
      Dxgi::{
        Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC},
        CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
        DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory4, IDXGISwapChain3,
      },
    },
    System::Threading::{CreateEventW, INFINITE, WaitForSingleObject},
    UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_POPUP},
  },
  core::{IUnknown, Interface, PCWSTR, w},
};

const BLUE: [u8; 4] = [0, 0, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];

/// A program that presents: a device, its queue and a swap chain, with what it takes to clear a frame and to read
/// one back.
struct Program {
  device: ID3D12Device,
  queue: ID3D12CommandQueue,
  swap_chain: IDXGISwapChain3,
  targets: ID3D12DescriptorHeap,
  allocator: ID3D12CommandAllocator,
  commands: ID3D12GraphicsCommandList,
  fence: ID3D12Fence,
  fence_value: u64,
  reached: HANDLE,
  width: u32,
  height: u32,
}

impl Program {
  fn new(width: u32, height: u32) -> windows::core::Result<Self> {
    // SAFETY (for the whole of this rig): Direct3D 12 and DXGI are called as their documentation asks, each
    // object alive for as long as it is used, on this one thread.
    unsafe {
      let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
      let mut device: Option<ID3D12Device> = None;
      D3D12CreateDevice(None::<&IUnknown>, D3D_FEATURE_LEVEL_11_0, &mut device)?;
      let device = device.expect("a device, since its creation succeeded");
      let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
        ..Default::default()
      })?;

      // Never shown: a swap chain needs a window, not a window on the screen.
      let window: HWND = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("STATIC"),
        PCWSTR::null(),
        WS_POPUP,
        0,
        0,
        width as i32,
        height as i32,
        None,
        None,
        None,
        None,
      )?;
      let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        // Keeps a presented frame in its buffer, where the test reads it.
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        ..Default::default()
      };
      let swap_chain: IDXGISwapChain3 = factory
        .CreateSwapChainForHwnd(&queue, window, &description, None, None)?
        .cast()?;

      let targets: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
        Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
        NumDescriptors: 1,
        ..Default::default()
      })?;
      let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
      let commands: ID3D12GraphicsCommandList =
        device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
      commands.Close()?;
      Ok(Self {
        fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
        reached: CreateEventW(None, false, false, None)?,
        device,
        queue,
        swap_chain,
        targets,
        allocator,
        commands,
        fence_value: 0,
        width,
        height,
      })
    }
  }

  /// Records commands, has the graphics card do them, and waits until it has.
  fn run(&mut self, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> windows::core::Result<()> {
    // SAFETY: as said in `new`; the allocator is reset only after the wait below.
    unsafe {
      self.allocator.Reset()?;
      self.commands.Reset(&self.allocator, None)?;
      record(&self.commands);
      self.commands.Close()?;
      self.queue.ExecuteCommandLists(&[Some(self.commands.cast()?)]);
      self.fence_value += 1;
      self.queue.Signal(&self.fence, self.fence_value)?;
      self.fence.SetEventOnCompletion(self.fence_value, self.reached)?;
      WaitForSingleObject(self.reached, INFINITE);
    }
    Ok(())
  }

  /// Draws a frame all blue, presents it, and gives back what went to the screen: four bytes a pixel.
  fn present(&mut self) -> windows::core::Result<Vec<u8>> {
    // SAFETY: as said in `new`.
    unsafe {
      let frame: ID3D12Resource = self.swap_chain.GetBuffer(self.swap_chain.GetCurrentBackBufferIndex())?;
      let target: D3D12_CPU_DESCRIPTOR_HANDLE = self.targets.GetCPUDescriptorHandleForHeapStart();
      self.device.CreateRenderTargetView(&frame, None, target);
      self.run(|commands| {
        commands.ResourceBarrier(&[transition(
          &frame,
          D3D12_RESOURCE_STATE_PRESENT,
          D3D12_RESOURCE_STATE_RENDER_TARGET,
        )]);
        commands.ClearRenderTargetView(target, &[0.0, 0.0, 1.0, 1.0], None);
        commands.ResourceBarrier(&[transition(
          &frame,
          D3D12_RESOURCE_STATE_RENDER_TARGET,
          D3D12_RESOURCE_STATE_PRESENT,
        )]);
      })?;

      self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
      // What the hook laid over the frame is through before this wait is.
      self.read(&frame)
    }
  }

  fn read(&mut self, frame: &ID3D12Resource) -> windows::core::Result<Vec<u8>> {
    // SAFETY: as said in `new`; the mapped memory is read within the footprint Direct3D gave.
    unsafe {
      let description = frame.GetDesc();
      let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
      let mut bytes = 0u64;
      self.device.GetCopyableFootprints(
        &description,
        0,
        1,
        0,
        Some(&mut footprint),
        None,
        None,
        Some(&mut bytes),
      );
      let mut copy: Option<ID3D12Resource> = None;
      self.device.CreateCommittedResource(
        &D3D12_HEAP_PROPERTIES {
          Type: D3D12_HEAP_TYPE_READBACK,
          ..Default::default()
        },
        D3D12_HEAP_FLAG_NONE,
        &D3D12_RESOURCE_DESC {
          Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
          Width: bytes,
          Height: 1,
          DepthOrArraySize: 1,
          MipLevels: 1,
          Format: DXGI_FORMAT_UNKNOWN,
          SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
          Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
          ..Default::default()
        },
        D3D12_RESOURCE_STATE_COPY_DEST,
        None,
        &mut copy,
      )?;
      let copy = copy.expect("a buffer, since its creation succeeded");

      self.run(|commands| {
        commands.ResourceBarrier(&[transition(
          frame,
          D3D12_RESOURCE_STATE_PRESENT,
          D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
        let to = D3D12_TEXTURE_COPY_LOCATION {
          pResource: borrowed(&copy),
          Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
          Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: footprint,
          },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
          pResource: borrowed(frame),
          Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
          Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        commands.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        commands.ResourceBarrier(&[transition(
          frame,
          D3D12_RESOURCE_STATE_COPY_SOURCE,
          D3D12_RESOURCE_STATE_PRESENT,
        )]);
      })?;

      let mut mapped = std::ptr::null_mut();
      copy.Map(0, None, Some(&mut mapped))?;
      let row = self.width as usize * 4;
      let mut pixels = Vec::with_capacity(row * self.height as usize);
      for y in 0..self.height as usize {
        let from = mapped.cast::<u8>().add(y * footprint.Footprint.RowPitch as usize);
        pixels.extend_from_slice(std::slice::from_raw_parts(from, row));
      }
      copy.Unmap(0, None);
      Ok(pixels)
    }
  }

  /// Presents frames until one is as `wanted`, for as long as a Ui could ever take to show.
  fn present_until(&mut self, what: &str, wanted: impl Fn(&[u8]) -> bool) -> Vec<u8> {
    for _ in 0..500 {
      let pixels = self.present().expect("a frame presented");
      if wanted(&pixels) {
        return pixels;
      }
      thread::sleep(Duration::from_millis(10));
    }
    panic!("no frame came with {what}");
  }

  fn resize(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
    // SAFETY: as said in `new`. Nothing here holds a buffer of the swap chain; if the hook did, this would fail.
    unsafe {
      self
        .swap_chain
        .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
    }
    self.width = width;
    self.height = height;
    Ok(())
  }

  fn pixel(&self, pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = (y * self.width + x) as usize * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
  }
}

/// A resource named in a structure, as Direct3D's structures name one: without a count of its own.
fn borrowed(resource: &ID3D12Resource) -> ManuallyDrop<Option<ID3D12Resource>> {
  // SAFETY: a copy of the pointer that is never released; it is used while `resource` lives.
  unsafe { std::mem::transmute_copy(resource) }
}

fn transition(
  resource: &ID3D12Resource,
  from: D3D12_RESOURCE_STATES,
  to: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
  D3D12_RESOURCE_BARRIER {
    Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
    Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
    Anonymous: D3D12_RESOURCE_BARRIER_0 {
      Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
        pResource: borrowed(resource),
        Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
        StateBefore: from,
        StateAfter: to,
      }),
    },
  }
}

const DOCUMENT: &str = "<rml><head><style>\
  body { display: block; width: 100%; height: 100%; } div { display: block; position: absolute; } \
  #solid { left: 20px; top: 10px; width: 100px; height: 50px; background: #ff0000; } \
  #half { left: 150px; top: 10px; width: 40px; height: 30px; background: #00ff0080; } \
  #corner { right: 0px; bottom: 0px; width: 20px; height: 20px; background: #ffff00; } \
  </style></head><body><div id=\"solid\"/><div id=\"half\"/><div id=\"corner\"/></body></rml>";

#[test]
fn a_ui_is_laid_over_the_frames_the_process_presents() {
  let mut program = Program::new(200, 100).expect("a program that presents");
  let untouched = program.present().expect("a frame");
  assert_eq!(
    program.pixel(&untouched, 70, 35),
    BLUE,
    "before the hook, a frame is what the program drew"
  );

  let frames = InFrame::install().expect("the hook");
  assert!(matches!(InFrame::install(), Err(InFrameError::Installed)));
  frames.send(|ui| {
    ui.load_document_text(DOCUMENT, "test.rml").expect("the document");
  });

  let pixels = program.present_until("the document over it", |pixels| {
    pixels[(35 * 200 + 70) * 4..][..4] == RED
  });
  assert_eq!(
    program.pixel(&pixels, 2, 2),
    BLUE,
    "the program's frame, where no element is"
  );
  assert_eq!(
    program.pixel(&pixels, 195, 95),
    YELLOW,
    "the element at the frame's far corner"
  );
  // Half see-through green over the program's blue: half of each.
  let [red, green, blue, alpha] = program.pixel(&pixels, 170, 25);
  assert_eq!((red, alpha), (0, 255));
  assert!(
    (126..=130).contains(&green) && (125..=129).contains(&blue),
    "{green} {blue}"
  );

  // A program that resizes its swap chain finds no buffer held, and the Ui follows to the new size.
  program.resize(320, 240).expect("the swap chain resized");
  let pixels = program.present_until("the document at the new size", |pixels| {
    pixels[(235 * 320 + 315) * 4..][..4] == YELLOW && pixels[(95 * 320 + 195) * 4..][..4] == BLUE
  });
  assert_eq!(
    program.pixel(&pixels, 70, 35),
    RED,
    "the box keeps its place and size in pixels"
  );
}
