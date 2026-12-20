use super::*;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{Interface, HRESULT, HSTRING, PWSTR},
    Win32::{
        Foundation::{HWND as Window, RECT},
        UI::Shell::SHCreateMemStream,
    },
};
use windows_sys::Win32::System::LibraryLoader::*;
static FILES: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/ui");
const URL: &str = "https://zapret-panel.invalid/";
pub struct Browser {
    pub view: ICoreWebView2,
    pub ctl: ICoreWebView2Controller,
}
impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            let _ = self.ctl.Close();
        }
    }
}
type Factory =
    unsafe extern "system" fn(*const u16, *const u16, *mut c_void, *mut c_void) -> HRESULT;
fn loader(home: &Path) -> std::result::Result<Factory, Box<dyn std::error::Error>> {
    let file = home.join("WebView2Loader-rust.dll");
    let dll = include_bytes!("../WebView2Loader.dll");
    if fs::read(&file).ok().as_deref() != Some(&dll[..]) {
        fs::write(&file, dll)?
    }
    unsafe {
        let module = LoadLibraryExW(
            system::wide(&file.to_string_lossy()).as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        );
        if module.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let f = GetProcAddress(
            module,
            c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast(),
        )
        .ok_or("WebView2Loader")?;
        Ok(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Factory,
        >(f))
    }
}
pub fn create(
    hwnd: HWND,
    home: &Path,
    width: i32,
    height: i32,
    tx: mpsc::Sender<String>,
) -> std::result::Result<Browser, Box<dyn std::error::Error>> {
    let factory = loader(home)?;
    let browser = system::wide(&home.join("Browser").to_string_lossy());
    let (send, recv) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |cb| unsafe {
            factory(null(), browser.as_ptr(), null_mut(), cb.as_raw())
                .ok()
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |hr, env| {
            hr?;
            let _ = send.send(env);
            Ok(())
        }),
    )?;
    let environment = recv.recv()?.ok_or("WebView2 environment")?;
    let env = environment.clone();
    let (send, recv) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |cb| unsafe {
            env.CreateCoreWebView2Controller(Window(hwnd), &cb)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |hr, ctl| {
            hr?;
            let _ = send.send(ctl);
            Ok(())
        }),
    )?;
    let ctl = recv.recv()?.ok_or("WebView2 controller")?;
    unsafe {
        ctl.SetBounds(RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        })?;
        ctl.SetIsVisible(true)?;
        let view = ctl.CoreWebView2()?;
        let opt = view.Settings()?;
        opt.SetAreDevToolsEnabled(false)?;
        opt.SetAreDefaultContextMenusEnabled(false)?;
        opt.SetIsZoomControlEnabled(false)?;
        opt.SetIsStatusBarEnabled(false)?;
        if let Ok(o) = opt.cast::<ICoreWebView2Settings3>() {
            o.SetAreBrowserAcceleratorKeysEnabled(false)?
        }
        let mut tok = 0;
        view.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut p = PWSTR::null();
                    args.Uri(&mut p)?;
                    args.SetCancel(CoTaskMemPWSTR::from(p).to_string() != URL)?
                }
                Ok(())
            })),
            &mut tok,
        )?;
        view.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    a.SetHandled(true)?
                }
                Ok(())
            })),
            &mut tok,
        )?;
        view.AddWebResourceRequestedFilter(
            &HSTRING::from("*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        )?;
        view.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut p = PWSTR::null();
                    args.Request()?.Uri(&mut p)?;
                    let url = CoTaskMemPWSTR::from(p).to_string();
                    let name = match url.strip_prefix(URL) {
                        Some("") => "index.html",
                        Some(n) => n,
                        None => "missing",
                    };
                    let (data, code, why) = match FILES.get_file(name) {
                        Some(f) => (f.contents(), 200, "OK"),
                        None => (&b"404"[..], 404, "Missing"),
                    };
                    let mime = if name.ends_with(".js") {
                        "text/javascript"
                    } else if name.ends_with(".css") {
                        "text/css"
                    } else {
                        "text/html"
                    };
                    let headers = HSTRING::from(format!(
                        "Content-Type: {mime}; charset=utf-8\r\nCache-Control: no-store"
                    ));
                    let stream = SHCreateMemStream(Some(data));
                    let resp = environment.CreateWebResourceResponse(
                        stream.as_ref(),
                        code,
                        &HSTRING::from(why),
                        &headers,
                    )?;
                    args.SetResponse(&resp)?;
                }
                Ok(())
            })),
            &mut tok,
        )?;
        view.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut p = PWSTR::null();
                    a.Source(&mut p)?;
                    if CoTaskMemPWSTR::from(p).to_string() == URL {
                        let mut value = PWSTR::null();
                        if a.TryGetWebMessageAsString(&mut value).is_ok() {
                            let _ = tx.send(CoTaskMemPWSTR::from(value).to_string());
                            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                                hwnd, WAKE, 0, 0,
                            );
                        }
                    }
                }
                Ok(())
            })),
            &mut tok,
        )?;
        view.Navigate(&HSTRING::from(URL))?;
        Ok(Browser { view, ctl })
    }
}
impl Browser {
    pub fn send(&self, msg: &str) {
        unsafe {
            let _ = self.view.PostWebMessageAsJson(&HSTRING::from(msg));
        }
    }
    pub fn show(&self, visible: bool) {
        unsafe {
            let _ = self.ctl.SetIsVisible(visible);
        }
    }
    pub fn script(&self, js: &str) {
        unsafe {
            let _ = self.view.ExecuteScript(
                &HSTRING::from(js),
                &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
            );
        }
    }
    pub fn capture(&self, path: &Path) -> std::result::Result<(), Box<dyn std::error::Error>> {
        unsafe {
            let stream = windows::Win32::UI::Shell::SHCreateStreamOnFileEx(
                &HSTRING::from(path.as_os_str()),
                0x1011,
                0,
                true,
                None,
            )?;
            let web = self.view.clone();
            CapturePreviewCompletedHandler::wait_for_async_operation(
                Box::new(move |cb| {
                    web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &cb)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(|hr| hr),
            )?;
        }
        Ok(())
    }
}
