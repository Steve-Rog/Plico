use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{w, ComInterface, BSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, HWND, S_FALSE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BSTR, VT_I4,
};
use windows::Win32::UI::Shell::{
    AssocQueryStringW, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows,
    SID_STopLevelBrowser, ShellExecuteW, ShellWindows, ASSOCF, ASSOCSTR_COMMAND, CSIDL_DESKTOP,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub(super) fn launch(path: &Path) -> Result<(), ()> {
    // SAFETY: pairing initialization with the guard keeps both shell paths in the same STA.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.map_err(|_| ())?;
    let _apartment = ComApartment;
    let path: Vec<u16> = path.as_os_str().encode_wide().collect();
    if !matches!(crate::admin::process_elevation(), Ok(false)) {
        return open_via_explorer(&path).map_err(|err| {
            log::warn!(
                "image edit: Explorer could not launch the editor (0x{:08X})",
                err.code().0
            );
        });
    }

    let path: Vec<u16> = path.into_iter().chain([0]).collect();
    // SAFETY: path and the verb are null-terminated and live until the call returns.
    let execute = |verb| unsafe {
        ShellExecuteW(
            HWND::default(),
            verb,
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
        .0
    };

    if execute(w!("edit")) > 32 || execute(w!("open")) > 32 {
        return Ok(());
    }

    Err(())
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: this guard exists only after a successful initialization on this worker thread.
        unsafe { CoUninitialize() };
    }
}

/// Delegates the file association to Explorer, which runs in the interactive user's session.
fn open_via_explorer(path: &[u16]) -> windows::core::Result<()> {
    // SAFETY: the caller initialized COM on this thread. The interfaces stay on this thread,
    // and all output pointers refer to locals.
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let location = int_variant(CSIDL_DESKTOP as i32);
        let empty = VARIANT::default();
        let mut hwnd = 0;
        let mut desktop = None;
        shell.FindWindowSW(
            &location,
            &empty,
            SWC_DESKTOP,
            &mut hwnd,
            SWFO_NEEDDISPATCH,
            &mut desktop,
        )?;
        let desktop = desktop.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let services: IServiceProvider = desktop.cast()?;
        let browser: IShellBrowser = services.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let background: IShellFolderViewDual =
            view.GetItemObject::<IDispatch>(SVGIO_BACKGROUND)?.cast()?;
        let application: IShellDispatch2 = background.Application()?.cast()?;
        let path = BSTR::from_wide(path)?;

        execute_using_shell(&application, &path, explorer_verb())
    }
}

/// Explorer does not report missing verbs reliably, so select the verb before requesting a launch.
fn explorer_verb() -> &'static str {
    let mut required = 0;
    // SAFETY: the inputs are null-terminated literals. A null output returns the required length
    // without retrieving or executing the registered command.
    let status = unsafe {
        AssocQueryStringW(
            ASSOCF(0),
            ASSOCSTR_COMMAND,
            w!(".png"),
            w!("edit"),
            PWSTR::null(),
            &mut required,
        )
    };
    if status == S_FALSE && required > 1 {
        "edit"
    } else {
        "open"
    }
}

/// Passes borrowed VARIANT arguments to ShellExecute. The owning BSTR lives across the call.
fn execute_using_shell(
    shell: &IShellDispatch2,
    path: &BSTR,
    verb: &str,
) -> windows::core::Result<()> {
    let operation = ManuallyDrop::new(BSTR::from(verb));
    let operation_arg = VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_BSTR,
                Anonymous: VARIANT_0_0_0 { bstrVal: operation },
                ..Default::default()
            }),
        },
    };
    // SAFETY: tags match the union fields, and the COM call borrows the BSTR arguments.
    let result = unsafe {
        shell.ShellExecute(
            path,
            VARIANT::default(),
            VARIANT::default(),
            operation_arg.clone(),
            int_variant(SW_SHOWNORMAL.0),
        )
    };
    // SAFETY: this is the only owner of the manually stored BSTR and the call has returned.
    unsafe {
        let mut inner = ManuallyDrop::into_inner(operation_arg.Anonymous.Anonymous);
        ManuallyDrop::drop(&mut inner.Anonymous.bstrVal);
    }
    result
}

fn int_variant(value: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                Anonymous: VARIANT_0_0_0 { lVal: value },
                ..Default::default()
            }),
        },
    }
}
