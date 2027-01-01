use super::com::{Guid, HResult, Interface, Unknown, created};
use super::macros::{constants, functions, interfaces, structs};
use super::window::{Hwnd, RECT};
use std::ffi::c_void;

functions! {
    link "d3d11" {
        fn D3D11CreateDevice(
            pAdapter: *mut c_void,
            DriverType: u32,
            Software: *mut c_void,
            Flags: u32,
            pFeatureLevels: *const u32,
            FeatureLevels: u32,
            SDKVersion: u32,
            ppDevice: *mut *mut c_void,
            pFeatureLevel: *mut u32,
            ppImmediateContext: *mut *mut c_void,
        ) -> HResult;
    }
}

structs! {
    struct DXGI_SAMPLE_DESC {
        Count: u32,
        Quality: u32,
    }
    struct DXGI_SWAP_CHAIN_DESC1 {
        Width: u32,
        Height: u32,
        Format: u32,
        Stereo: i32,
        SampleDesc: DXGI_SAMPLE_DESC,
        BufferUsage: u32,
        BufferCount: u32,
        Scaling: u32,
        SwapEffect: u32,
        AlphaMode: u32,
        Flags: u32,
    }
    struct DXGI_PRESENT_PARAMETERS {
        DirtyRectsCount: u32,
        pDirtyRects: *const RECT,
        pScrollRect: *const RECT,
        pScrollOffset: *const c_void,
    }
}

constants! {
    D3D_DRIVER_TYPE_HARDWARE: u32 = 1;
    D3D_DRIVER_TYPE_WARP: u32 = 5;
    D3D11_CREATE_DEVICE_BGRA_SUPPORT: u32 = 0x20;
    D3D11_SDK_VERSION: u32 = 7;
    DXGI_ALPHA_MODE_IGNORE: u32 = 3;
    DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
    DXGI_MWA_NO_ALT_ENTER: u32 = 2;
    DXGI_SCALING_NONE: u32 = 1;
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL: u32 = 3;
    DXGI_USAGE_RENDER_TARGET_OUTPUT: u32 = 0x20;
}

interfaces! {
    interface ID3D11Device: Unknown = "db6f6ddb-ac77-4e88-8253-819df9bbf140" {
        39 => fn GetDeviceRemovedReason() -> HResult;
    }
    interface IDXGIObject: Unknown = "aec22fb8-76f3-4639-9be0-28eb43a67a2e" {
        6 => fn GetParent(riid: *const Guid, ppParent: *mut *mut c_void) -> HResult;
    }
    interface IDXGIDevice: IDXGIObject = "54ec77fa-1377-44e6-8c32-88fd5f44c84c" {
        7 => fn GetAdapter(pAdapter: *mut *mut c_void) -> HResult;
    }
    interface IDXGIAdapter: IDXGIObject = "2411e7e1-12ac-4ccf-bd14-9798e8534dc0" {}
    interface IDXGIFactory: IDXGIObject = "7b7166ec-21c7-44ae-b21a-c9ae321ae369" {
        8 => fn MakeWindowAssociation(WindowHandle: *mut c_void, Flags: u32) -> HResult;
    }
    interface IDXGIFactory2: IDXGIFactory = "50c83a1c-e072-4c48-87b0-3630fa36a6d0" {
        15 => fn CreateSwapChainForHwnd(
            pDevice: *mut c_void,
            hWnd: *mut c_void,
            pDesc: *const DXGI_SWAP_CHAIN_DESC1,
            pFullscreenDesc: *const c_void,
            pRestrictToOutput: *mut c_void,
            ppSwapChain: *mut *mut c_void,
        ) -> HResult;
    }
    interface IDXGISurface: Unknown = "cafcb56c-6ac3-4889-bf47-9e23bbd260ec" {}
    interface IDXGISwapChain: Unknown = "310d36a0-d2e7-4c0a-aa04-6a9d23b8886a" {
        9 => fn GetBuffer(
            Buffer: u32,
            riid: *const Guid,
            ppSurface: *mut *mut c_void,
        ) -> HResult;
        13 => fn ResizeBuffers(
            BufferCount: u32,
            Width: u32,
            Height: u32,
            NewFormat: u32,
            SwapChainFlags: u32,
        ) -> HResult;
    }
    interface IDXGISwapChain1: IDXGISwapChain = "790a45f7-0d42-4876-983a-0a55cfe6f4aa" {
        22 => fn Present1(
            SyncInterval: u32,
            PresentFlags: u32,
            pPresentParameters: *const DXGI_PRESENT_PARAMETERS,
        ) -> HResult;
    }
}

const BUFFERS: u32 = 2;

pub(crate) struct GraphicsDevice {
    device: ID3D11Device,
    pub(super) dxgi: IDXGIDevice,
    factory: IDXGIFactory2,
    hardware: bool,
}

impl GraphicsDevice {
    pub(crate) fn new() -> Result<Self, HResult> {
        Self::with_driver(D3D_DRIVER_TYPE_HARDWARE)
            .or_else(|_| Self::with_driver(D3D_DRIVER_TYPE_WARP))
    }

    fn with_driver(driver: u32) -> Result<Self, HResult> {
        // SAFETY: the null arguments select the defaults, and the
        // result is valid storage.
        let call = |device: *mut *mut c_void| unsafe {
            D3D11CreateDevice(
                std::ptr::null_mut(),
                driver,
                std::ptr::null_mut(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                std::ptr::null(),
                0,
                D3D11_SDK_VERSION,
                device,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        // SAFETY: a successful call stores a new device.
        let device: ID3D11Device = unsafe { created(call) }?;
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: the result is valid storage.
        let call = |adapter: *mut *mut c_void| unsafe { dxgi.GetAdapter(adapter) };
        // SAFETY: a successful call stores a new reference to the adapter.
        let adapter: IDXGIAdapter = unsafe { created(call) }?;
        // SAFETY: the identifier and the result are valid.
        let call =
            |factory: *mut *mut c_void| unsafe { adapter.GetParent(&IDXGIFactory2::IID, factory) };
        // SAFETY: a successful call stores an object of the type of the
        // identifier.
        let factory: IDXGIFactory2 = unsafe { created(call) }?;
        Ok(Self {
            device,
            dxgi,
            factory,
            hardware: driver == D3D_DRIVER_TYPE_HARDWARE,
        })
    }

    pub(crate) fn is_hardware(&self) -> bool {
        self.hardware
    }

    pub(crate) fn is_lost(&self) -> bool {
        // SAFETY: the call has no conditions.
        unsafe { self.device.GetDeviceRemovedReason() }
            .ok()
            .is_err()
    }

    pub(crate) fn swap_chain(
        &self,
        window: Hwnd,
        (width, height): (u32, u32),
    ) -> Result<SwapChain, HResult> {
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: width.max(1),
            Height: height.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFERS,
            Scaling: DXGI_SCALING_NONE,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..DXGI_SWAP_CHAIN_DESC1::default()
        };
        // SAFETY: the device and the description are valid, and DXGI
        // refuses a handle that is not a live window.
        let call = |chain: *mut *mut c_void| unsafe {
            self.factory.CreateSwapChainForHwnd(
                self.device.as_raw(),
                window.raw(),
                &raw const description,
                std::ptr::null(),
                std::ptr::null_mut(),
                chain,
            )
        };
        // SAFETY: a successful call stores a new swap chain.
        let chain = unsafe { created(call) }?;
        // SAFETY: DXGI refuses a handle that is not a live window.
        let _ = unsafe {
            self.factory
                .MakeWindowAssociation(window.raw(), DXGI_MWA_NO_ALT_ENTER)
        };
        Ok(SwapChain(chain))
    }
}

pub(crate) struct SwapChain(IDXGISwapChain1);

impl SwapChain {
    pub(crate) fn resize(&self, (width, height): (u32, u32)) -> Result<(), HResult> {
        // SAFETY: the painter released each buffer, or the call fails.
        unsafe {
            self.0.ResizeBuffers(
                BUFFERS,
                width.max(1),
                height.max(1),
                DXGI_FORMAT_B8G8R8A8_UNORM,
                0,
            )
        }
        .ok()
    }

    pub(super) fn surface(&self) -> Result<IDXGISurface, HResult> {
        // SAFETY: the identifier and the result are valid.
        let call =
            |surface: *mut *mut c_void| unsafe { self.0.GetBuffer(0, &IDXGISurface::IID, surface) };
        // SAFETY: a successful call stores an object of the type of the
        // identifier.
        unsafe { created(call) }
    }

    pub(crate) fn present(&self, dirty: Option<RECT>) -> Result<(), HResult> {
        let parameters = DXGI_PRESENT_PARAMETERS {
            DirtyRectsCount: u32::from(dirty.is_some()),
            pDirtyRects: dirty.as_ref().map_or(std::ptr::null(), |rect| rect),
            ..DXGI_PRESENT_PARAMETERS::default()
        };
        // SAFETY: the parameters and the rectangle are valid for the call.
        unsafe { self.0.Present1(0, 0, &raw const parameters) }.ok()
    }
}
