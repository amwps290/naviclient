//! Monitors desktop session and OS shutdown signals on Linux.
//!
//! Used as a defense-in-depth signal alongside window decoration awareness so
//! `close_minimizes` and transient quit warnings never stall logout/shutdown.

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    use std::time::Duration;

    use smol::stream::StreamExt as _;
    use tokio::runtime::Handle;
    use tokio::task::JoinHandle;
    use zbus::names::BusName;

    const BUS_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
    const KDE_SHUTDOWN_NAME: &str = "org.kde.Shutdown";

    pub(super) struct Monitor {
        kde_shutdown: Arc<AtomicBool>,
        logind_shutdown: Arc<AtomicBool>,
        tasks: Vec<JoinHandle<()>>,
    }

    impl Monitor {
        pub(super) fn start(runtime: &Handle) -> Self {
            let kde_shutdown = Arc::new(AtomicBool::new(false));
            let logind_shutdown = Arc::new(AtomicBool::new(false));

            let kde_flag = kde_shutdown.clone();
            let kde_task = runtime.spawn(async move {
                if let Err(error) = watch_kde_shutdown(kde_flag).await {
                    log::debug!("KDE shutdown monitor unavailable: {error:#}");
                }
            });

            let logind_flag = logind_shutdown.clone();
            let logind_task = runtime.spawn(async move {
                if let Err(error) = watch_logind_shutdown(logind_flag).await {
                    log::debug!("logind shutdown monitor unavailable: {error:#}");
                }
            });

            Self {
                kde_shutdown,
                logind_shutdown,
                tasks: vec![kde_task, logind_task],
            }
        }

        pub(super) fn is_ending(&self) -> bool {
            self.kde_shutdown.load(Ordering::Acquire)
                || self.logind_shutdown.load(Ordering::Acquire)
        }
    }

    impl Drop for Monitor {
        fn drop(&mut self) {
            for task in &self.tasks {
                task.abort();
            }
        }
    }

    async fn watch_kde_shutdown(flag: Arc<AtomicBool>) -> anyhow::Result<()> {
        let connection =
            tokio::time::timeout(BUS_CONNECT_TIMEOUT, zbus::Connection::session()).await??;
        let dbus = zbus::fdo::DBusProxy::new(&connection).await?;
        let mut stream = dbus
            .receive_name_owner_changed_with_args(&[(0, KDE_SHUTDOWN_NAME)])
            .await?;

        let bus_name = BusName::try_from(KDE_SHUTDOWN_NAME)?;
        if dbus.name_has_owner(bus_name).await.unwrap_or(false) {
            flag.store(true, Ordering::Release);
        }

        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let ending = args.new_owner().is_some();
            flag.store(ending, Ordering::Release);
            log::debug!("KDE shutdown service owner changed; session_ending={ending}");
        }
        Ok(())
    }

    async fn watch_logind_shutdown(flag: Arc<AtomicBool>) -> anyhow::Result<()> {
        let connection =
            tokio::time::timeout(BUS_CONNECT_TIMEOUT, zbus::Connection::system()).await??;
        let proxy = zbus::Proxy::new(
            &connection,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await?;
        let mut stream = proxy.receive_signal("PrepareForShutdown").await?;

        if proxy
            .get_property::<bool>("PreparingForShutdown")
            .await
            .unwrap_or(false)
        {
            flag.store(true, Ordering::Release);
        }

        while let Some(signal) = stream.next().await {
            if let Ok(ending) = signal.body().deserialize::<bool>() {
                flag.store(ending, Ordering::Release);
                log::debug!("logind PrepareForShutdown signal; session_ending={ending}");
            }
        }
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use tokio::runtime::Handle;

    pub(super) struct Monitor;

    impl Monitor {
        pub(super) fn start(_runtime: &Handle) -> Self {
            Self
        }

        pub(super) fn is_ending(&self) -> bool {
            false
        }
    }
}

pub(in crate::app) struct SessionShutdownMonitor(imp::Monitor);

impl SessionShutdownMonitor {
    pub(in crate::app) fn start(runtime: &tokio::runtime::Handle) -> Self {
        Self(imp::Monitor::start(runtime))
    }

    pub(in crate::app) fn is_ending(&self) -> bool {
        self.0.is_ending()
    }
}
