//! 单实例支持：确保同一时间只有一个应用实例。
//! 第二个实例启动时会向已运行实例发送"激活窗口"信号后退出。
//!
//! Windows：命名互斥体检测 + 命名事件通知激活；其他平台暂为 no-op。

#[cfg(target_os = "windows")]
mod imp {
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject,
    };

    const MUTEX_NAME: &str = "Local\\NavidromeClient.SingleInstance";
    const ACTIVATE_EVENT_NAME: &str = "Local\\NavidromeClient.Activate";

    /// 激活事件句柄以 `AtomicIsize` 暴露给主循环轮询；由 `Guard` 负责生命周期。
    static ACTIVATE_EVENT: AtomicIsize = AtomicIsize::new(0);

    pub(super) struct Guard {
        mutex: isize,
        activate_event: isize,
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVATE_EVENT.store(0, Ordering::Release);
            unsafe {
                if self.activate_event != 0 {
                    CloseHandle(self.activate_event as HANDLE);
                }
                if self.mutex != 0 {
                    CloseHandle(self.mutex as HANDLE);
                }
            }
        }
    }

    /// 尝试成为单例；若已有实例在运行则通知其激活窗口并返回 `None`。
    pub(super) fn acquire() -> Option<Guard> {
        unsafe {
            let name = wide(MUTEX_NAME);
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if mutex.is_null() {
                return Some(Guard {
                    mutex: 0,
                    activate_event: 0,
                });
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                // 已有实例在运行：触发其激活事件后返回。
                CloseHandle(mutex);
                let event_name = wide(ACTIVATE_EVENT_NAME);
                let event = CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr());
                if !event.is_null() {
                    SetEvent(event);
                    CloseHandle(event);
                }
                None
            } else {
                let event_name = wide(ACTIVATE_EVENT_NAME);
                let event = CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr());
                let event_raw = if event.is_null() { 0 } else { event as isize };
                ACTIVATE_EVENT.store(event_raw, Ordering::Release);
                Some(Guard {
                    mutex: mutex as isize,
                    activate_event: event_raw,
                })
            }
        }
    }

    /// 非阻塞检查是否收到"激活窗口"信号；供主循环轮询。
    pub(super) fn poll_activation() -> bool {
        let handle = ACTIVATE_EVENT.load(Ordering::Acquire);
        if handle == 0 {
            return false;
        }
        unsafe { WaitForSingleObject(handle as HANDLE, 0) == WAIT_OBJECT_0 }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    pub(super) struct Guard {
        socket_path: Option<PathBuf>,
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(path) = self.socket_path.take() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    static ACTIVATED: AtomicBool = AtomicBool::new(false);

    fn socket_path() -> PathBuf {
        if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
            let trimmed = runtime.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("navidrome-client.sock");
            }
        }
        let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
        std::env::temp_dir().join(format!("navidrome-client-{user}.sock"))
    }

    pub(super) fn acquire() -> Option<Guard> {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
            let _ = stream.write_all(b"activate\n");
            return None;
        }
        // Clean up a stale socket left behind after a crash, then bind.
        let _ = std::fs::remove_file(&path);
        let Ok(listener) = UnixListener::bind(&path) else {
            return Some(Guard { socket_path: None });
        };
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        let _ = std::thread::Builder::new()
            .name("single-instance-listener".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if incoming.is_ok() {
                        ACTIVATED.store(true, Ordering::Release);
                    }
                }
            });
        Some(Guard {
            socket_path: Some(path),
        })
    }

    pub(super) fn poll_activation() -> bool {
        ACTIVATED.swap(false, Ordering::AcqRel)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod imp {
    pub(super) struct Guard;

    pub(super) fn acquire() -> Option<Guard> {
        Some(Guard)
    }

    pub(super) fn poll_activation() -> bool {
        false
    }
}

/// 持有单实例锁的守卫；Drop 时清理底层互斥体句柄或 Unix socket。
pub struct SingleInstanceGuard(#[allow(dead_code)] imp::Guard);

/// 尝试成为单例；若已有实例在运行则通知其激活窗口并返回 `None`。
pub fn acquire() -> Option<SingleInstanceGuard> {
    imp::acquire().map(SingleInstanceGuard)
}

/// 检查是否收到"激活窗口"信号（主循环轮询）。
pub fn poll_activation() -> bool {
    imp::poll_activation()
}
