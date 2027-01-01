# choscorui-linux

`choscorui-linux` is the Linux backend of ChoscorUI, for Wayland and X11. The `choscorui` facade re-exports it as `choscorui::platform`. The crate is an implementation detail, so applications depend on the facade and not on this crate.

The backend uses Wayland when `WAYLAND_DISPLAY` is set, and X11 otherwise. Set `CHOSCORUI_BACKEND` to `wayland` or `x11` to select one. Set `CHOSCORUI_PAINTER=cairo` to paint without the GPU.

## System libraries

The backend loads each library at run time with `dlopen`, so a build needs no system library packages. A library that does not load disables only the features that need it:

| Library | Soname | Use | When it does not load |
| --- | --- | --- | --- |
| libwayland-client | `libwayland-client.so.0` | The Wayland connection | No Wayland windows |
| libxcb, libX11, libX11-xcb | `libxcb.so.1`, `libX11.so.6`, `libX11-xcb.so.1` | The X11 connection: Xlib opens it and reads the events, and xcb sends the requests | No X11 windows |
| libxkbcommon | `libxkbcommon.so.0` | Keymaps, key state, and compose sequences | No windows on either display server |
| libcairo | `libcairo.so.2` | The Cairo painter, captures, and the masks and glyphs of the GLES painter | Windows open, but each paint fails and leaves the region clear |
| libfreetype, libharfbuzz, libfontconfig | `libfreetype.so.6`, `libharfbuzz.so.0`, `libfontconfig.so.1` | Text | `text_shaping` is `Unsupported`, and the controls use estimated text metrics |
| libEGL, libGLESv2, libwayland-egl | `libEGL.so.1`, `libGLESv2.so.2`, `libwayland-egl.so.1` | The GLES painter. X11 does not use libwayland-egl. | Windows paint with Cairo |
| libwayland-cursor | `libwayland-cursor.so.0` | Xcursor themes on Wayland | Without `wp_cursor_shape_v1`, only custom cursor images show |
| libxkbcommon-x11 | `libxkbcommon-x11.so.0` | The X11 keymap from XKB | The X11 keyboard has no keymap |
| libxcb-xkb, libxcb-xinput, libxcb-shm, libxcb-present, libxcb-randr, libxcb-render, libxcb-cursor | `.so.1` for xcb-xkb, `.so.0` for the others | The X11 extensions | The client uses the fallback of each extension |
| libxcb-xtest | `libxcb-xtest.so.0` | `Window::simulate_pointer` and `Window::simulate_key`, for tests | The call returns `Error::Library` |
| libdbus-1 | `libdbus-1.so.3` | Desktop services and accessibility | No D-Bus services and no AT-SPI bridge |
| libcanberra | `libcanberra.so.0` | The alert sound when the display server has no bell | No sound |
| libenchant-2 | `libenchant-2.so.2` | The spelling checker, with the dictionaries of the system | `spelling` is `Unsupported` |
| libpng16, libturbojpeg | `libpng16.so.16`, `libturbojpeg.so.0` | PNG and JPEG images | `image_codecs` is `Unsupported` |
| giflib, libtiff, libwebp, libheif | `libgif.so.7`, `libtiff.so.6` or `libtiff.so.5`, `libwebp.so.7`, `libheif.so.1` | GIF, TIFF, WebP, and HEIF images | That format returns `ImageError::UnsupportedFormat` |

## Display server features

### Wayland protocols

The compositor must have `wl_compositor` version 4 or later, `wl_shm`, `xdg_wm_base`, and `wl_seat`. Without one of them, `Application::new` returns `Error::MissingProtocol`. The other protocols are optional:

| Protocol | Use | Without it |
| --- | --- | --- |
| `zxdg_decoration_manager_v1` | Server-side decorations | The toolkit draws the title bar |
| `wp_fractional_scale_manager_v1` with `wp_viewporter` | Fractional scale | The integer scale of `preferred_buffer_scale`, or the largest scale of the outputs of the window |
| `wp_cursor_shape_manager_v1` | Cursor shapes that the compositor draws | Cursors of the Xcursor theme |
| `xdg_activation_v1` | Focus for a new window | The compositor decides the focus |
| `zwp_text_input_manager_v3` | Input methods | `input_methods` is `Unsupported` |
| `wl_data_device_manager` | Clipboard and drag and drop | `clipboard` and `drag_and_drop` are `Unsupported` |
| `xdg_wm_dialog_v1` | Modal dialogs | The dialog is a child window without the modal hint |
| `xdg_system_bell_v1` | The alert sound | libcanberra plays the sound |
| `zxdg_output_manager_v1` | Logical screen rectangles | The rectangles come from the output mode and scale |
| `zxdg_exporter_v2` | The parent window of portal dialogs | Portal dialogs have no parent window |
| `zwp_pointer_gestures_v1` | Touchpad pinches as `Gesture` events | The windows send no `Gesture` events |

### X11 extensions

The X11 client needs only the core protocol. It uses these extensions when the server has them:

| Extension | Use | Without it |
| --- | --- | --- |
| XKB | The keymap, the modifier state, detectable auto-repeat, and the bell | No keymap and no XKB bell |
| XInput 2.2 | Pointer events, smooth scroll valuators, and touch events | Core pointer events, and no touch events |
| MIT-SHM | Shared images for the paint | `PutImage` in parts |
| Present | The pace of the Cairo paints. | A Cairo paint starts at once when the shared image is free |
| RandR | The rectangles and the physical sizes of the monitors, and their change events | The root window is the only screen, with the physical size of the screen |
| RENDER | Cursors from images | The arrow shows |
| XTEST | `Window::simulate_pointer` and `Window::simulate_key`, for tests | The call fails |

The xcb-cursor library loads the cursors of the cursor theme. Without it, the cursors come from the core cursor font.
