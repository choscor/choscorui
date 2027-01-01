use super::network::{Duplex, dial, problem};
use super::{Bytes, Natives, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use mlua::{BString, UserData, UserDataRef};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::{UdpSocket, lookup_host};
use tokio::sync::Mutex;

const CHUNK: usize = 64 * 1024;

struct Connection {
    reader: Mutex<ReadHalf<Box<dyn Duplex>>>,
    writer: Mutex<WriteHalf<Box<dyn Duplex>>>,
}

struct Tcp(Arc<Connection>);

impl UserData for Tcp {}

struct Udp(Arc<UdpSocket>);

impl UserData for Udp {}

pub(super) fn module() -> Module {
    Module::new(
        "socket",
        include_str!("../../luau/socket.luau"),
        |runtime| {
            let (connect, send) = (runtime.permissions(), runtime.permissions());
            Ok(Natives::new(runtime, "socket")?
                .waitable(
                    "connect",
                    move |_, (host, port, secure): (String, u16, bool)| {
                        connect.host(&host, Some(port))?;
                        Ok(async move {
                            let (reader, writer) =
                                tokio::io::split(dial(&host, port, secure).await?);
                            Ok(Tcp(Arc::new(Connection {
                                reader: Mutex::new(reader),
                                writer: Mutex::new(writer),
                            })))
                        })
                    },
                )?
                .waitable("read", |_, handle: UserDataRef<Tcp>| {
                    let connection = handle.0.clone();
                    Ok(async move {
                        let mut bytes = vec![0; CHUNK];
                        let mut reader = connection.reader.lock().await;
                        let count = reader.read(&mut bytes).await.map_err(problem)?;
                        bytes.truncate(count);
                        Ok((count > 0).then(|| BString::from(bytes)))
                    })
                })?
                .waitable("write", |_, (handle, data): (UserDataRef<Tcp>, Bytes)| {
                    let connection = handle.0.clone();
                    Ok(async move {
                        let mut writer = connection.writer.lock().await;
                        writer.write_all(&data.0).await.map_err(problem)?;
                        writer.flush().await.map_err(problem)
                    })
                })?
                .waitable("close", |_, handle: UserDataRef<Tcp>| {
                    let connection = handle.0.clone();
                    Ok(async move {
                        let _ = connection.writer.lock().await.shutdown().await;
                        Ok(())
                    })
                })?
                .waitable("bind", |_, port: Option<u16>| {
                    Ok(async move {
                        let address = (Ipv4Addr::UNSPECIFIED, port.unwrap_or(0));
                        let socket = UdpSocket::bind(address).await.map_err(problem)?;
                        socket.set_broadcast(true).map_err(problem)?;
                        let port = socket.local_addr().map_err(problem)?.port();
                        Ok((Udp(Arc::new(socket)), port))
                    })
                })?
                .waitable(
                    "sendTo",
                    move |_, (handle, host, port, data): (UserDataRef<Udp>, String, u16, Bytes)| {
                        send.host(&host, Some(port))?;
                        let socket = handle.0.clone();
                        Ok(async move {
                            let address = lookup_host((host.as_str(), port))
                                .await
                                .map_err(problem)?
                                .find(SocketAddr::is_ipv4)
                                .ok_or_else(|| {
                                    Fault::new(Kind::Network, format!("{host} has no IPv4 address"))
                                })?;
                            let sent = socket.send_to(&data.0, address).await.map_err(problem)?;
                            if sent < data.0.len() {
                                return Err(invalid("the message is too large"));
                            }
                            Ok(())
                        })
                    },
                )?
                .waitable("receiveFrom", |_, handle: UserDataRef<Udp>| {
                    let socket = handle.0.clone();
                    Ok(async move {
                        let mut bytes = vec![0; CHUNK];
                        let (count, from) = socket.recv_from(&mut bytes).await.map_err(problem)?;
                        bytes.truncate(count);
                        Ok((BString::from(bytes), from.ip().to_string(), from.port()))
                    })
                })?
                .finish())
        },
    )
}
