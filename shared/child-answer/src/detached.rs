use std::io;
use std::process::{Child, Command};

#[cfg(windows)]
static LAUNCHING_DETACHED: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(windows)]
#[expect(
    clippy::disallowed_methods,
    reason = "spawn_detached is the launch of a child nobody waits for"
)]
pub fn spawn_detached(command: &mut Command) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::{
        GetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };

    const STANDARD_HANDLE_IDS: [u32; 3] = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);

    let _launching = LAUNCHING_DETACHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // SAFETY: every call touches only this process's three standard handles. Reading a handle or
    // its flags borrows nothing and fails only by returning null or zero; only the inherit flag is
    // written; a null standard handle is a documented state; and each handle and flag read here is
    // restored, still open, before the block ends.
    unsafe {
        let ours: [HANDLE; 3] = STANDARD_HANDLE_IDS.map(|id| GetStdHandle(id));
        let inherited: [Option<u32>; 3] = ours.map(|handle| {
            let mut flags = 0;
            (GetHandleInformation(handle, &mut flags) != 0).then_some(flags & HANDLE_FLAG_INHERIT)
        });
        for handle in ours {
            SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
        }
        for id in STANDARD_HANDLE_IDS {
            SetStdHandle(id, std::ptr::null_mut());
        }

        let spawned = command.spawn();

        for (id, handle) in STANDARD_HANDLE_IDS.into_iter().zip(ours) {
            SetStdHandle(id, handle);
        }
        for (handle, flags) in ours.into_iter().zip(inherited) {
            if let Some(flags) = flags {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, flags);
            }
        }
        spawned
    }
}

#[cfg(not(windows))]
#[expect(
    clippy::disallowed_methods,
    reason = "spawn_detached is the launch of a child nobody waits for"
)]
pub fn spawn_detached(command: &mut Command) -> io::Result<Child> {
    command.spawn()
}
