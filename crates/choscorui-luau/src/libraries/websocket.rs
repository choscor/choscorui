use super::http::read_headers;
use super::network::{CONNECT_LIMIT, Duplex, dial, explain};
use super::{Bytes, Natives, invalid, luau};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use mlua::{IntoLua, Lua, LuaString, Table, UserData, UserDataRef, Value};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::{WebSocketStream, client_async};
use url::Url;

type Stream = WebSocketStream<Box<dyn Duplex>>;

struct Connection {
    outgoing: Mutex<SplitSink<Stream, Message>>,
    incoming: Mutex<SplitStream<Stream>>,
}

struct Handle(Arc<Connection>);

impl UserData for Handle {}

enum Received {
    Text(String),
    Binary(Vec<u8>),
    Closed,
}

impl IntoLua for Received {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Self::Text(text) => lua.create_string(text).map(Value::String),
            Self::Binary(bytes) => lua.create_buffer(bytes).map(Value::Buffer),
            Self::Closed => Ok(Value::Nil),
        }
    }
}

pub(super) fn module() -> Module {
    Module::new(
        "websocket",
        include_str!("../../luau/websocket.luau"),
        |runtime| {
            let permissions = runtime.permissions();
            Ok(
                Natives::new(runtime, "websocket")?
                    .waitable(
                        "connect",
                        move |_, (text, options): (String, Option<Table>)| {
                            let url = Url::parse(&text).map_err(|problem| {
                                invalid(format!("{text:?} is not a URL: {problem}"))
                            })?;
                            let secure = match url.scheme() {
                                "ws" => false,
                                "wss" => true,
                                _ => {
                                    return Err(invalid(format!(
                                        "{text:?} is not a WebSocket URL"
                                    )));
                                }
                            };
                            permissions.url(&url)?;
                            let (Some(host), Some(port)) =
                                (url.host_str(), url.port_or_known_default())
                            else {
                                return Err(invalid(format!("{text:?} has no host")));
                            };
                            let host = host.to_owned();
                            let mut request =
                                url.as_str().into_client_request().map_err(invalid)?;
                            if let Some(options) = options {
                                request.headers_mut().extend(read_headers(&options)?);
                                let protocols: Option<Vec<String>> =
                                    options.get("protocols").map_err(luau)?;
                                if let Some(protocols) = protocols {
                                    let protocols =
                                        protocols.join(", ").parse().map_err(invalid)?;
                                    request
                                        .headers_mut()
                                        .insert(SEC_WEBSOCKET_PROTOCOL, protocols);
                                }
                            }
                            Ok(async move {
                                let stream = dial(&host, port, secure).await?;
                                let (stream, response) = tokio::time::timeout(
                                    CONNECT_LIMIT,
                                    client_async(request, stream),
                                )
                                .await
                                .map_err(|_| {
                                    Fault::new(Kind::Timeout, "the server did not answer")
                                })?
                                .map_err(|error| explain(&error))?;
                                let protocol = response
                                    .headers()
                                    .get(SEC_WEBSOCKET_PROTOCOL)
                                    .and_then(|protocol| protocol.to_str().ok())
                                    .map(str::to_owned);
                                let (outgoing, incoming) = stream.split();
                                let connection = Connection {
                                    outgoing: Mutex::new(outgoing),
                                    incoming: Mutex::new(incoming),
                                };
                                Ok((Handle(Arc::new(connection)), protocol))
                            })
                        },
                    )?
                    .waitable(
                        "send",
                        |_, (handle, text): (UserDataRef<Handle>, LuaString)| {
                            let text = super::utf8(&text, "the text")?;
                            let connection = handle.0.clone();
                            Ok(async move { send(&connection, Message::text(text)).await })
                        },
                    )?
                    .waitable(
                        "sendBytes",
                        |_, (handle, data): (UserDataRef<Handle>, Bytes)| {
                            let connection = handle.0.clone();
                            Ok(async move { send(&connection, Message::binary(data.0)).await })
                        },
                    )?
                    .waitable("receive", |_, handle: UserDataRef<Handle>| {
                        let connection = handle.0.clone();
                        Ok(async move { receive(&connection).await })
                    })?
                    .waitable(
                        "close",
                        |_,
                         (handle, code, reason): (
                            UserDataRef<Handle>,
                            Option<u16>,
                            Option<String>,
                        )| {
                            let connection = handle.0.clone();
                            let frame = CloseFrame {
                                code: code.unwrap_or(1000).into(),
                                reason: reason.unwrap_or_default().into(),
                            };
                            Ok(async move {
                                match send(&connection, Message::Close(Some(frame))).await {
                                    Err(fault) if fault.kind != Kind::Invalid => Err(fault),
                                    _ => Ok(()),
                                }
                            })
                        },
                    )?
                    .finish(),
            )
        },
    )
}

async fn send(connection: &Connection, message: Message) -> Result<(), Fault> {
    connection
        .outgoing
        .lock()
        .await
        .send(message)
        .await
        .map_err(|error| match error {
            Error::ConnectionClosed | Error::AlreadyClosed | Error::Protocol(_) => {
                Fault::new(Kind::Invalid, "the connection is closed")
            }
            error => explain(&error),
        })
}

async fn receive(connection: &Connection) -> Result<Received, Fault> {
    let mut incoming = connection.incoming.lock().await;
    loop {
        match incoming.next().await {
            Some(Ok(Message::Text(text))) => return Ok(Received::Text(text.to_string())),
            Some(Ok(Message::Binary(bytes))) => return Ok(Received::Binary(bytes.to_vec())),
            Some(Ok(_)) => {}
            None | Some(Err(Error::ConnectionClosed | Error::AlreadyClosed)) => {
                return Ok(Received::Closed);
            }
            Some(Err(error)) => return Err(explain(&error)),
        }
    }
}
