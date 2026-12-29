//! Phase B3 D-Bus services (Linux): `org.freedesktop.FileManager1` and the
//! `org.freedesktop.impl.portal.FileChooser` backend.
//!
//! Both live on their own zbus connection/thread, never on the UI thread:
//! xdg-desktop-portal waits for the backend name while apps make blocking
//! portal calls during startup, so a backend that shared the GUI thread
//! could deadlock against the portal (Lunar's portal.rs documents this).
//! Requests are handed to the owner (GUI or headless `--service`) as
//! [`ServiceEvent`]s over a channel; picker answers come back on a oneshot.
//!
//! Routing: FileChooser requests from programs in `picker_apps` (Brave,
//! Chrome, Chromium, VS Code, Antigravity by default) get Dalil's picker;
//! every other program's request is forwarded to the GTK backend unchanged,
//! so other apps see the dialog they always did. The caller is known from
//! the request handle, which carries its D-Bus name; the bus maps that to a
//! pid, and /proc to the executable.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::message::Header;
use zbus::wire::{OwnedObjectPath, OwnedVariant, Variant};

use crate::hard::{
    PickFilter, PickMode, file_uri_to_path, path_to_file_uri, picker_listed, portal_sender_of,
};

pub const FM1_NAME: &str = "org.freedesktop.FileManager1";
pub const FM1_PATH: &str = "/org/freedesktop/FileManager1";
pub const PORTAL_NAME: &str = "org.freedesktop.impl.portal.desktop.dalil";
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER_IFACE: &str = "org.freedesktop.impl.portal.FileChooser";
const GTK_BACKEND: &str = "org.freedesktop.impl.portal.desktop.gtk";

/// Picker request/answer types live in `crate::hard` (cross-platform);
/// re-exported here for the service's own callers.
pub use crate::hard::{PickRequestData, PickedData};

/// One thing the service asks its owner to do.
pub enum ServiceEvent {
    ShowFolders(Vec<PathBuf>),
    ShowItems(Vec<PathBuf>),
    ShowProperties(Vec<PathBuf>),
    Pick {
        id: u64,
        request: PickRequestData,
        reply: Sender<Option<PickedData>>,
    },
    /// The requesting app closed its dialog (portal Request.Close).
    PickCancelled(u64),
}

type WakeFn = Arc<dyn Fn() + Send + Sync>;

/// A running service. Dropping it releases the bus names.
pub struct ServiceHandle {
    pub events: Receiver<ServiceEvent>,
    /// Whether Dalil owns `org.freedesktop.FileManager1`.
    pub file_manager1: bool,
    /// Whether Dalil owns the FileChooser portal backend name.
    pub portal: bool,
    _connection: zbus::Connection,
}

struct FileManager1 {
    tx: Sender<ServiceEvent>,
    wake: WakeFn,
}

impl FileManager1 {
    fn send(&self, event: ServiceEvent) {
        if self.tx.send(event).is_ok() {
            (self.wake)();
        }
    }
    fn paths(uris: &[String]) -> Vec<PathBuf> {
        uris.iter()
            .filter_map(|uri| file_uri_to_path(uri))
            .collect()
    }
}

#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl FileManager1 {
    async fn show_folders(&self, uris: Vec<String>, _startup_id: String) {
        let paths = Self::paths(&uris);
        if !paths.is_empty() {
            self.send(ServiceEvent::ShowFolders(paths));
        }
    }
    async fn show_items(&self, uris: Vec<String>, _startup_id: String) {
        let paths = Self::paths(&uris);
        if !paths.is_empty() {
            self.send(ServiceEvent::ShowItems(paths));
        }
    }
    async fn show_item_properties(&self, uris: Vec<String>, _startup_id: String) {
        let paths = Self::paths(&uris);
        if !paths.is_empty() {
            self.send(ServiceEvent::ShowProperties(paths));
        }
    }
}

struct PortalRequest {
    tx: Sender<ServiceEvent>,
    wake: WakeFn,
    id: u64,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl PortalRequest {
    async fn close(&self) {
        if self.tx.send(ServiceEvent::PickCancelled(self.id)).is_ok() {
            (self.wake)();
        }
    }
}

struct PortalBackend {
    tx: Sender<ServiceEvent>,
    wake: WakeFn,
    picker_apps: Vec<String>,
    next_id: AtomicU64,
}

type PortalReply = zbus::fdo::Result<(u32, HashMap<String, OwnedVariant>)>;

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl PortalBackend {
    async fn open_file(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> zbus::fdo::Result<(u32, HashMap<String, OwnedVariant>)> {
        let mode = if option_bool(&options, "directory") {
            PickMode::Folder
        } else {
            PickMode::Open {
                multiple: option_bool(&options, "multiple"),
            }
        };
        self.route(
            "OpenFile",
            handle,
            app_id,
            parent_window,
            title,
            options,
            mode,
            &header,
            connection,
        )
        .await
    }

    async fn save_file(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> zbus::fdo::Result<(u32, HashMap<String, OwnedVariant>)> {
        let name = option_string(&options, "current_name")
            .or_else(|| {
                option_path(&options, "current_file")
                    .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            })
            .unwrap_or_default();
        self.route(
            "SaveFile",
            handle,
            app_id,
            parent_window,
            title,
            options,
            PickMode::Save { name },
            &header,
            connection,
        )
        .await
    }

    async fn save_files(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> zbus::fdo::Result<(u32, HashMap<String, OwnedVariant>)> {
        let names = option_paths(&options, "files")
            .iter()
            .filter_map(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        self.route(
            "SaveFiles",
            handle,
            app_id,
            parent_window,
            title,
            options,
            PickMode::SaveFiles { names },
            &header,
            connection,
        )
        .await
    }
}

impl PortalBackend {
    #[allow(clippy::too_many_arguments)]
    async fn route(
        &self,
        method: &str,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedVariant>,
        mode: PickMode,
        header: &Header<'_>,
        connection: &zbus::Connection,
    ) -> PortalReply {
        if !self.caller_listed(&handle, header, connection).await {
            return forward_to_gtk(
                connection,
                method,
                handle,
                app_id,
                parent_window,
                title,
                options,
            )
            .await;
        }
        let (filters, current_filter) = parse_filters(&options);
        let accept = option_string(&options, "accept_label")
            .map(|label| label.replace('_', ""))
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| mode.default_accept().to_owned());
        let title = if title.trim().is_empty() {
            mode.default_title().to_owned()
        } else {
            title
        };
        let current_folder = option_path(&options, "current_folder").or_else(|| {
            option_path(&options, "current_file").and_then(|p| p.parent().map(|p| p.to_path_buf()))
        });
        let request = PickRequestData {
            mode,
            title,
            accept,
            filters: filters.clone(),
            current_filter,
            current_folder,
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        // Export the Request object so the caller can cancel (Close).
        let _ = connection
            .object_server()
            .at(
                handle.clone(),
                PortalRequest {
                    tx: self.tx.clone(),
                    wake: Arc::clone(&self.wake),
                    id,
                },
            )
            .await;
        let (reply_tx, reply_rx) = channel::<Option<PickedData>>();
        let sent = self.tx.send(ServiceEvent::Pick {
            id,
            request,
            reply: reply_tx,
        });
        let picked = if sent.is_ok() {
            (self.wake)();
            wait_reply(reply_rx).await
        } else {
            None
        };
        let _ = connection
            .object_server()
            .remove::<PortalRequest, _>(handle)
            .await;
        Ok(match picked {
            Some(picked) if !picked.paths.is_empty() => {
                let mut results: HashMap<String, OwnedVariant> = HashMap::new();
                let uris: Vec<String> = picked.paths.iter().map(|p| path_to_file_uri(p)).collect();
                if let Ok(value) = OwnedVariant::try_from(Variant::from(uris)) {
                    results.insert("uris".into(), value);
                }
                if let Some(index) = picked.filter
                    && let Some(filter) = filters.get(index)
                    && let Ok(value) = OwnedVariant::try_from(Variant::from(filter_variant(filter)))
                {
                    results.insert("current_filter".into(), value);
                }
                if let Ok(value) = OwnedVariant::try_from(Variant::from(true)) {
                    results.insert("writable".into(), value);
                }
                (0, results)
            }
            _ => (1, HashMap::new()), // cancelled
        })
    }

    async fn caller_listed(
        &self,
        handle: &OwnedObjectPath,
        header: &Header<'_>,
        connection: &zbus::Connection,
    ) -> bool {
        let sender = header
            .sender()
            .map(|name| name.to_string())
            .or_else(|| portal_sender_of(handle.as_str()));
        let Some(sender) = sender else {
            return false;
        };
        let pid = connection
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "GetConnectionUnixProcessID",
                &(sender.as_str(),),
            )
            .await
            .ok()
            .and_then(|reply| reply.body().deserialize::<u32>().ok());
        let Some(pid) = pid else {
            return false;
        };
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).unwrap_or_else(|_| {
            let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
            PathBuf::from(comm.trim())
        });
        picker_listed(&exe, &self.picker_apps)
    }
}

async fn forward_to_gtk(
    connection: &zbus::Connection,
    method: &str,
    handle: OwnedObjectPath,
    app_id: String,
    parent_window: String,
    title: String,
    options: HashMap<String, OwnedVariant>,
) -> PortalReply {
    let reply = connection
        .call_method(
            Some(GTK_BACKEND),
            PORTAL_PATH,
            Some(CHOOSER_IFACE),
            method,
            &(handle, app_id, parent_window, title, options),
        )
        .await
        .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))?;
    reply
        .body()
        .deserialize::<(u32, HashMap<String, OwnedVariant>)>()
        .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
}

/// Wait for the owner's picker answer without blocking a runtime thread.
async fn wait_reply(rx: Receiver<Option<PickedData>>) -> Option<PickedData> {
    loop {
        match rx.try_recv() {
            Ok(answer) => return answer,
            Err(std::sync::mpsc::TryRecvError::Empty) => sleep(Duration::from_millis(40)).await,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
        }
    }
}

async fn sleep(duration: Duration) {
    let mut done = false;
    std::future::poll_fn(|cx| {
        if done {
            return std::task::Poll::Ready(());
        }
        done = true;
        let waker = cx.waker().clone();
        std::thread::spawn(move || {
            std::thread::sleep(duration);
            waker.wake();
        });
        std::task::Poll::Pending
    })
    .await
}

fn option_bool(options: &HashMap<String, OwnedVariant>, key: &str) -> bool {
    options
        .get(key)
        .and_then(|value| bool::try_from(value.clone()).ok())
        .unwrap_or(false)
}

fn option_string(options: &HashMap<String, OwnedVariant>, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|value| String::try_from(value.clone()).ok())
}

/// Portal paths travel as `ay` (nul-terminated byte arrays).
fn option_path(options: &HashMap<String, OwnedVariant>, key: &str) -> Option<PathBuf> {
    let bytes = Vec::<u8>::try_from(options.get(key)?.clone()).ok()?;
    let bytes: Vec<u8> = bytes.into_iter().take_while(|byte| *byte != 0).collect();
    (!bytes.is_empty()).then(|| PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
}

fn option_paths(options: &HashMap<String, OwnedVariant>, key: &str) -> Vec<PathBuf> {
    let Some(value) = options.get(key) else {
        return Vec::new();
    };
    Vec::<Vec<u8>>::try_from(value.clone())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|bytes| {
            let bytes: Vec<u8> = bytes.into_iter().take_while(|byte| *byte != 0).collect();
            (!bytes.is_empty()).then(|| PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
        })
        .collect()
}

type FilterVariant = (String, Vec<(u32, String)>);

fn filter_variant(filter: &PickFilter) -> FilterVariant {
    let mut entries: Vec<(u32, String)> =
        filter.globs.iter().map(|glob| (0, glob.clone())).collect();
    entries.extend(filter.mimes.iter().map(|mime| (1, mime.clone())));
    (filter.name.clone(), entries)
}

fn filter_from_variant(variant: &FilterVariant) -> PickFilter {
    let mut filter = PickFilter {
        name: variant.0.clone(),
        ..PickFilter::default()
    };
    for (kind, value) in &variant.1 {
        match kind {
            0 => filter.globs.push(value.clone()),
            1 => filter.mimes.push(value.clone()),
            _ => {}
        }
    }
    filter
}

/// `filters` is `a(sa(us))`, `current_filter` is `(sa(us))`.
fn parse_filters(options: &HashMap<String, OwnedVariant>) -> (Vec<PickFilter>, usize) {
    let filters: Vec<PickFilter> = options
        .get("filters")
        .and_then(|value| Vec::<FilterVariant>::try_from(value.clone()).ok())
        .unwrap_or_default()
        .iter()
        .map(filter_from_variant)
        .collect();
    let current = options
        .get("current_filter")
        .and_then(|value| FilterVariant::try_from(value.clone()).ok())
        .and_then(|variant| {
            let wanted = filter_from_variant(&variant);
            filters.iter().position(|filter| *filter == wanted)
        })
        .unwrap_or(0);
    (filters, current)
}

/// Start both services on the session bus. Names that another process
/// already owns are reported as `false` (not an error): a running Dalil GUI
/// or Nautilus may legitimately hold them.
pub fn start_service(
    picker_apps: Vec<String>,
    wake: impl Fn() + Send + Sync + 'static,
) -> Result<ServiceHandle, String> {
    let wake: WakeFn = Arc::new(wake);
    let (tx, events) = channel::<ServiceEvent>();
    let connection = zbus::block_on(async {
        zbus::connection::Builder::session()
            .serve_at(
                FM1_PATH,
                FileManager1 {
                    tx: tx.clone(),
                    wake: Arc::clone(&wake),
                },
            )
            .serve_at(
                PORTAL_PATH,
                PortalBackend {
                    tx,
                    wake,
                    picker_apps,
                    next_id: AtomicU64::new(0),
                },
            )
            .build()
            .await
    })
    .map_err(|error| error.to_string())?;

    let request = |name: &str, flags: RequestNameFlags| {
        zbus::block_on(connection.request_name_with_flags(name, flags))
            .map(|reply| {
                matches!(
                    reply,
                    RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
                )
            })
            .unwrap_or(false)
    };
    // FileManager1: take over when the previous owner allows replacement
    // (Nautilus does not, so this normally applies at next login).
    let file_manager1 = request(
        FM1_NAME,
        RequestNameFlags::DO_NOT_QUEUE | RequestNameFlags::ALLOW_REPLACEMENT,
    );
    let portal = request(PORTAL_NAME, RequestNameFlags::DO_NOT_QUEUE);
    Ok(ServiceHandle {
        events,
        file_manager1,
        portal,
        _connection: connection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A private session bus via dbus-daemon, like desktop::launch tests.
    struct Bus {
        daemon: std::process::Child,
        address: String,
    }

    impl Bus {
        fn start() -> Option<Self> {
            let mut daemon = std::process::Command::new("dbus-daemon")
                .args(["--session", "--print-address=1", "--nofork"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok()?;
            use std::io::BufRead;
            let mut address = String::new();
            std::io::BufReader::new(daemon.stdout.take()?)
                .read_line(&mut address)
                .ok()?;
            Some(Self {
                daemon,
                address: address.trim().to_owned(),
            })
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    #[test]
    fn file_manager1_and_portal_routing_on_a_private_bus() {
        let Some(bus) = Bus::start() else {
            eprintln!("skipped: dbus-daemon is not installed");
            return;
        };
        // Point the service at the private bus. Tests in this binary run in
        // parallel, so use a dedicated address via the builder instead of
        // the environment: start_service uses the session bus, therefore
        // this test drives the same interfaces through an explicit address.
        let (tx, events) = channel::<ServiceEvent>();
        let wake: WakeFn = Arc::new(|| {});
        let address = bus.address.clone();
        let service = zbus::block_on(async {
            zbus::connection::Builder::address(address.as_str())
                .serve_at(
                    FM1_PATH,
                    FileManager1 {
                        tx: tx.clone(),
                        wake: Arc::clone(&wake),
                    },
                )
                .serve_at(
                    PORTAL_PATH,
                    PortalBackend {
                        tx,
                        // This test process is the "listed app": match its exe.
                        picker_apps: vec![
                            std::env::current_exe()
                                .unwrap()
                                .file_name()
                                .unwrap()
                                .to_string_lossy()
                                .into_owned(),
                        ],
                        wake,
                        next_id: AtomicU64::new(0),
                    },
                )
                .name(FM1_NAME)
                .name(PORTAL_NAME)
                .build()
                .await
        })
        .unwrap();

        let address = bus.address.clone();
        let client = zbus::block_on(async {
            zbus::connection::Builder::address(address.as_str())
                .build()
                .await
        })
        .unwrap();

        // FileManager1 ShowItems reaches the owner as local paths.
        zbus::block_on(client.call_method(
            Some(FM1_NAME),
            FM1_PATH,
            Some(FM1_NAME),
            "ShowItems",
            &(vec!["file:///home/mo/a%20b.txt".to_owned()], String::new()),
        ))
        .unwrap();
        match events.recv_timeout(Duration::from_secs(5)).unwrap() {
            ServiceEvent::ShowItems(paths) => {
                assert_eq!(paths, vec![PathBuf::from("/home/mo/a b.txt")])
            }
            _ => panic!("expected ShowItems"),
        }

        // Portal OpenFile from a listed app: owner answers, caller gets URIs.
        let handle =
            OwnedObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_99/token1")
                .unwrap();
        let options: HashMap<String, OwnedVariant> = HashMap::from([(
            "multiple".to_owned(),
            OwnedVariant::try_from(Variant::from(true)).unwrap(),
        )]);
        let call = std::thread::spawn(move || {
            zbus::block_on(client.call_method(
                Some(PORTAL_NAME),
                PORTAL_PATH,
                Some(CHOOSER_IFACE),
                "OpenFile",
                &(handle, "org.example.App", "", "Open files", options),
            ))
            .unwrap()
            .body()
            .deserialize::<(u32, HashMap<String, OwnedVariant>)>()
            .unwrap()
        });
        match events.recv_timeout(Duration::from_secs(5)).unwrap() {
            ServiceEvent::Pick { request, reply, .. } => {
                assert_eq!(request.mode, PickMode::Open { multiple: true });
                reply
                    .send(Some(PickedData {
                        paths: vec![PathBuf::from("/home/mo/a b.txt")],
                        filter: None,
                    }))
                    .unwrap();
            }
            _ => panic!("expected Pick"),
        }
        let (code, results) = call.join().unwrap();
        assert_eq!(code, 0);
        let uris = Vec::<String>::try_from(results["uris"].clone()).unwrap();
        assert_eq!(uris, vec!["file:///home/mo/a%20b.txt"]);
        drop(service);
    }
}
