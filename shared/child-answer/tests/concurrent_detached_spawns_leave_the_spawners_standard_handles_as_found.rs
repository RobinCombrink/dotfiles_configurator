//! Own test binary: swaps the process's standard handles while it spawns, so no
//! other test may share its process.
#[cfg(windows)]
const ROLE_VARIABLE: &str = "CONCURRENT_DETACHED_TEST_ROLE";
#[cfg(windows)]
const EXIT_AT_ONCE: &str = "exit-at-once";

#[cfg(windows)]
const SPAWNING_THREADS: usize = 8;
#[cfg(windows)]
const SPAWNS_PER_THREAD: usize = 40;

fn main() {
    libtest_filter::exit_when_named();
    #[cfg(windows)]
    {
        if std::env::var(ROLE_VARIABLE).as_deref() == Ok(EXIT_AT_ONCE) {
            return;
        }
        concurrent_detached_spawns_leave_the_standard_handles_as_found();
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StandardHandle {
    handle: usize,
    inherit_flag: Option<u32>,
}

#[cfg(windows)]
const STANDARD_HANDLE_IDS: [u32; 3] = {
    use windows_sys::Win32::System::Console::{
        STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
};

#[cfg(windows)]
fn standard_handles() -> [StandardHandle; 3] {
    use windows_sys::Win32::Foundation::{GetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::GetStdHandle;

    // SAFETY: reading this process's standard handles and their flags borrows nothing and fails
    // only by returning null or zero.
    STANDARD_HANDLE_IDS.map(|id| unsafe {
        let handle = GetStdHandle(id);
        let mut flags = 0;
        let inherit_flag =
            (GetHandleInformation(handle, &mut flags) != 0).then_some(flags & HANDLE_FLAG_INHERIT);
        StandardHandle {
            handle: handle as usize,
            inherit_flag,
        }
    })
}

#[cfg(windows)]
fn restore(found: [StandardHandle; 3]) {
    use windows_sys::Win32::System::Console::SetStdHandle;

    for (id, standard) in STANDARD_HANDLE_IDS.into_iter().zip(found) {
        // SAFETY: the handle was this process's own standard handle when the test began and is
        // still open, since nothing in this binary closes it.
        unsafe { SetStdHandle(id, standard.handle as *mut core::ffi::c_void) };
    }
}

#[cfg(windows)]
fn spawn_detached_repeatedly() {
    use std::process::Stdio;

    use child_answer::git_environment::unredirected;

    for _ in 0..SPAWNS_PER_THREAD {
        let mut command =
            unredirected(std::env::current_exe().expect("this test binary's own path"));
        command
            .env(ROLE_VARIABLE, EXIT_AT_ONCE)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = child_answer::spawn_detached(&mut command).expect("to spawn the child");
        child.wait().expect("to wait for the child");
    }
}

#[cfg(windows)]
fn concurrent_detached_spawns_leave_the_standard_handles_as_found() {
    let found = standard_handles();
    assert_ne!(
        found[1].handle, 0,
        "this process has no standard output, so a nulled one could not be told apart"
    );

    let spawners: Vec<_> = (0..SPAWNING_THREADS)
        .map(|_| std::thread::spawn(spawn_detached_repeatedly))
        .collect();
    for spawner in spawners {
        spawner.join().expect("a spawning thread finished");
    }

    let left = standard_handles();
    if left != found {
        restore(found);
    }
    assert_eq!(
        left, found,
        "{SPAWNING_THREADS} threads spawning detached at once changed this process's standard handles"
    );
    println!(
        "{} detached spawns across {SPAWNING_THREADS} threads left the standard handles as found",
        SPAWNING_THREADS * SPAWNS_PER_THREAD
    );
}
