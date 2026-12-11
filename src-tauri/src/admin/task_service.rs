//! Registers the elevated-launch tasks through the Task Scheduler COM API, from the XML text in
//! memory. `schtasks /Create /XML` reads the definition from a file, and a file in the user's
//! temporary folder can be swapped by any process of the user between the write and the read:
//! it would get a highest-privilege task with an action of its choice.

use windows::core::BSTR;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::TaskScheduler::{
    IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TaskScheduler, TASK_ACTION_EXEC,
    TASK_ACTION_TYPE, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN,
};
use windows::Win32::System::Variant::VARIANT;

use super::task_xml::{task_actions_match, TaskAction};
use crate::core::{AppError, Result};

/// Joins this thread to COM for the guard's lifetime, unless it already is in an apartment.
struct ComScope {
    joined: bool,
}

impl ComScope {
    fn enter() -> Self {
        // SAFETY: balanced in Drop when it succeeds. A thread already in a single-threaded
        // apartment reports RPC_E_CHANGED_MODE and can use COM as it is.
        let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Self { joined }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: matches the successful CoInitializeEx of `enter` on this thread; every COM
            // object of the scope is released before the guard drops.
            unsafe { CoUninitialize() };
        }
    }
}

/// Creates or replaces the task `name` in the root folder from `xml`, then reads its stored
/// definition back: it must hold exactly one action, which starts `exe` with `arguments`. The
/// task is deleted when it does not. Needs an elevated process for a highest-privilege task.
pub(super) fn register_task(name: &str, xml: &str, exe: &str, arguments: &str) -> Result<()> {
    let _com = ComScope::enter();
    let folder = root_folder()?;

    // SAFETY: plain COM calls on live interfaces; empty VARIANTs mean "not given".
    let task = unsafe {
        folder.RegisterTask(
            &BSTR::from(name),
            &BSTR::from(xml),
            TASK_CREATE_OR_UPDATE.0,
            VARIANT::default(),
            VARIANT::default(),
            TASK_LOGON_INTERACTIVE_TOKEN,
            VARIANT::default(),
        )
    }
    .map_err(com_error(
        "failed to register the administrator launch task",
    ))?;

    let actions = registered_actions(&task);
    drop(task);
    match actions {
        Ok(actions) if task_actions_match(&actions, exe, arguments) => Ok(()),
        Ok(actions) => {
            log::warn!("administrator launch task {name} stored unexpected actions: {actions:?}");
            delete_registered(&folder, name);
            Err(AppError::Other(anyhow::anyhow!(
                "the administrator launch task does not start Plico"
            )))
        }
        Err(err) => {
            delete_registered(&folder, name);
            Err(err)
        }
    }
}

/// The root task folder of the local Task Scheduler.
fn root_folder() -> Result<ITaskFolder> {
    // SAFETY: plain COM calls; empty VARIANTs connect to this computer as the current user.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)
            .map_err(com_error("failed to open the Task Scheduler"))?;
        service
            .Connect(
                VARIANT::default(),
                VARIANT::default(),
                VARIANT::default(),
                VARIANT::default(),
            )
            .map_err(com_error("failed to connect to the Task Scheduler"))?;
        let folder = service
            .GetFolder(&BSTR::from("\\"))
            .map_err(com_error("failed to open the Task Scheduler root folder"))?;
        Ok(folder)
    }
}

/// The actions of a registered task, as the Task Scheduler stored them.
fn registered_actions(task: &IRegisteredTask) -> Result<Vec<TaskAction>> {
    use windows::core::ComInterface;

    // SAFETY: plain COM calls on live interfaces; out parameters are initialized locals.
    unsafe {
        let collection = task
            .Definition()
            .and_then(|definition| definition.Actions())
            .map_err(com_error(
                "failed to read the administrator launch task actions",
            ))?;
        let mut count = 0_i32;
        collection.Count(&mut count).map_err(com_error(
            "failed to count the administrator launch task actions",
        ))?;

        let mut actions = Vec::new();
        // The collection is 1-based.
        for index in 1..=count {
            let action = collection.get_Item(index).map_err(com_error(
                "failed to read an administrator launch task action",
            ))?;
            let mut kind = TASK_ACTION_TYPE::default();
            action.Type(&mut kind).map_err(com_error(
                "failed to read an administrator launch task action type",
            ))?;
            if kind != TASK_ACTION_EXEC {
                actions.push(TaskAction::Other);
                continue;
            }

            let exec: IExecAction = action.cast().map_err(com_error(
                "failed to read an administrator launch task command",
            ))?;
            let mut command = BSTR::new();
            let mut arguments = BSTR::new();
            let mut working_directory = BSTR::new();
            exec.Path(&mut command)
                .and_then(|()| exec.Arguments(&mut arguments))
                .and_then(|()| exec.WorkingDirectory(&mut working_directory))
                .map_err(com_error(
                    "failed to read an administrator launch task command",
                ))?;
            actions.push(TaskAction::Exec {
                command: command.to_string(),
                arguments: arguments.to_string(),
                working_directory: working_directory.to_string(),
            });
        }

        Ok(actions)
    }
}

/// Turns a COM failure into plain text while this thread is still in COM: the error can hold a
/// COM object (its rich error information), which must not outlive the [`ComScope`].
fn com_error(action: &'static str) -> impl Fn(windows::core::Error) -> AppError {
    move |err| {
        AppError::Other(anyhow::anyhow!(
            "{action}: {} ({:#010x})",
            err.message(),
            err.code().0
        ))
    }
}

/// Deletes the task `name` from `folder`. Best effort: logs a failure.
fn delete_registered(folder: &ITaskFolder, name: &str) {
    // SAFETY: plain COM call on a live interface.
    if let Err(err) = unsafe { folder.DeleteTask(&BSTR::from(name), 0) } {
        log::warn!("failed to delete the administrator launch task {name}: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::register_task;
    use crate::admin::task_xml::scheduled_task_xml;

    /// Registers, checks and deletes a throwaway task at the least privilege, which needs no
    /// elevation. Touches the real Task Scheduler: run by hand with `--ignored`.
    #[test]
    #[ignore = "registers a throwaway scheduled task on this computer"]
    fn registers_a_task_from_memory_and_reads_it_back() {
        let name = "PlicoQaComRegisterTest";
        let exe = r"C:\Windows\System32\notepad.exe";
        let arguments = "--plico-admin-restarted";
        let sid = crate::admin::windows::current_user_sid().unwrap();
        let xml =
            scheduled_task_xml(exe, &sid, arguments).replace("HighestAvailable", "LeastPrivilege");

        let registered = register_task(name, &xml, exe, arguments);
        let mismatch = register_task(name, &xml, exe, "--other");

        let _com = super::ComScope::enter();
        let folder = super::root_folder().unwrap();
        // SAFETY: plain COM call on a live interface.
        let left = unsafe { folder.GetTask(&windows::core::BSTR::from(name)) };
        if left.is_ok() {
            super::delete_registered(&folder, name);
        }

        registered.unwrap();
        assert!(mismatch.is_err());
        assert!(left.is_err(), "a mismatching task must be deleted");
    }
}
