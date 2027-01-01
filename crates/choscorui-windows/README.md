# choscorui-windows

`choscorui-windows` is the Windows backend of ChoscorUI. The `choscorui` facade re-exports it as `choscorui::platform`. The crate is an implementation detail, so applications depend on the facade and not on this crate.

`Application` and `Window` are not `Send` and not `Sync`. Create and use them on one UI thread. `Poster` is the handle for worker threads.

## System libraries

The backend uses only the libraries that Windows supplies:

| Library | Use |
| --- | --- |
| User32, DWM | Windows, screens, pointers, and the keyboard |
| Direct3D 11, DXGI, Direct2D | The painter. Without a GPU, it uses WARP, the software renderer of Windows. |
| DirectWrite | Text |
| IMM32 | Input methods |
| UI Automation | Accessibility |

Without Direct3D 11, the backend name is `headless` and `App::run` returns an error.

## Support

- The title bar and the window borders come from Windows, in the light or dark style of the app.
- ChoscorUI draws the menu bar, the context menus, and the alerts in the window.
- A window moves and changes its size while the app continues to paint.
- The clipboard and drag and drop carry text, HTML, links, images, files, and custom formats to other apps and from them.
- The file dialogs, the recycle bin, the links, the font files, and the power requests use the services of Windows.
- An app can claim the links of its own scheme, but not `http`, `https`, or `file`. The user selects the app for those links in the Windows settings.
- The image formats depend on the codecs that the user installs. HEIC and WebP can need an extension from the Microsoft Store.
- Notifications need an app id. The first one writes the name of the app to `HKEY_CURRENT_USER\Software\Classes\AppUserModelId`.
- A status item shows its image near the clock. Its title is the tooltip.
- The badge and the progress show on the taskbar button of each window. Windows has no Dock, so the Dock menu gives `Unsupported`.
- The spelling checker uses the languages that the user installs.
- The printer "Microsoft Print to PDF" makes the PDF files. Without this printer, `pdf` gives `Unsupported`.
- Screen readers and other clients of UI Automation can read and control each window.
- An app can examine the capabilities with `choscorui::capabilities()`.
