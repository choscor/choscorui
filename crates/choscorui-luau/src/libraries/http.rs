use super::fs::Draft;
use super::network::{CONNECT_LIMIT, explain, tls};
use super::{Bytes, Natives, blocking, invalid, luau};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::{Access, Links, Permissions};
use mlua::{BString, FromLua, IntoLua, Lua, Table, UserData, UserDataRef, Value};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::multipart::{Form, Part};
use reqwest::redirect::Policy;
use reqwest::{Body, Client, Method, Response, Url};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

const IDLE_LIMIT: Duration = Duration::from_secs(60);
const PROGRESS_STEP: Duration = Duration::from_millis(100);
const MAX_REDIRECTS: usize = 10;
const MAX_BODY: u64 = 64 << 20;

struct Http {
    permissions: Arc<Permissions>,
    client: OnceLock<Result<Client, Fault>>,
}

impl Http {
    fn client(&self) -> Result<Client, Fault> {
        self.client
            .get_or_init(|| {
                let mut secure = (*tls()?).clone();
                secure.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
                let permissions = self.permissions.clone();
                let redirects = Policy::custom(move |attempt| {
                    let from = attempt.previous().last().map(Url::scheme);
                    if attempt.previous().len() > MAX_REDIRECTS {
                        return attempt.error(network("the server redirects too many times"));
                    }
                    if from == Some("https") && attempt.url().scheme() != "https" {
                        return attempt.error(network("the server redirects to an insecure URL"));
                    }
                    match permissions.url(attempt.url()) {
                        Ok(()) => attempt.follow(),
                        Err(fault) => attempt.error(fault),
                    }
                });
                Client::builder()
                    .tls_backend_preconfigured(secure)
                    .redirect(redirects)
                    .connect_timeout(CONNECT_LIMIT)
                    .read_timeout(IDLE_LIMIT)
                    .user_agent(concat!("choscorui/", env!("CARGO_PKG_VERSION")))
                    .build()
                    .map_err(|error| explain(&error))
            })
            .clone()
    }

    async fn send(&self, request: Request) -> Result<Response, Fault> {
        let mut builder = self
            .client()?
            .request(request.method, request.url)
            .headers(request.headers);
        if let Some(timeout) = request.timeout {
            builder = builder.timeout(timeout);
        }
        let builder = match request.content {
            Content::None => builder,
            Content::Bytes(bytes) => builder.body(bytes),
            Content::Form(fields) => {
                let mut form = url::form_urlencoded::Serializer::new(String::new());
                form.extend_pairs(&fields);
                builder
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(form.finish())
            }
            Content::File(path) => {
                let (body, size) = self.file(&path).await?;
                builder.header("content-length", size).body(body)
            }
            Content::Parts(parts) => {
                let mut form = Form::new();
                for part in parts {
                    form = form.part(part.name.clone(), self.part(part).await?);
                }
                builder.multipart(form)
            }
        };
        builder.send().await.map_err(described)
    }

    async fn file(&self, path: &str) -> Result<(Body, u64), Fault> {
        let (permissions, name) = (self.permissions.clone(), path.to_owned());
        let (file, size) = blocking(move || {
            let found = permissions.path(&name, Access::Read, Links::Follow)?;
            let file = std::fs::File::open(found).map_err(|error| Fault::io(&error, &name))?;
            let size = file.metadata().map_err(|error| Fault::io(&error, &name))?;
            Ok((file, size.len()))
        })
        .await?;
        Ok((Body::from(tokio::fs::File::from_std(file)), size))
    }

    async fn part(&self, field: Field) -> Result<Part, Fault> {
        let mut part = match (field.value, field.file) {
            (Some(value), None) => Part::bytes(value),
            (None, Some(path)) => {
                let (body, size) = self.file(&path).await?;
                let name = field.file_name.or_else(|| {
                    std::path::Path::new(&path)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                });
                Part::stream_with_length(body, size).file_name(name.unwrap_or_default())
            }
            _ => return Err(invalid("each part needs either a value or a file")),
        };
        if let Some(kind) = field.content_type {
            part = part.mime_str(&kind).map_err(invalid)?;
        }
        Ok(part)
    }
}

fn network(message: &str) -> Fault {
    Fault::new(Kind::Network, message)
}

fn described(error: reqwest::Error) -> Fault {
    let mut fault = explain(&error);
    if error.is_timeout() {
        fault.kind = Kind::Timeout;
    } else if error.is_builder() {
        fault.kind = Kind::Invalid;
    }
    fault
}

enum Content {
    None,
    Bytes(Vec<u8>),
    Form(BTreeMap<String, String>),
    File(String),
    Parts(Vec<Field>),
}

struct Field {
    name: String,
    value: Option<Vec<u8>>,
    file: Option<String>,
    file_name: Option<String>,
    content_type: Option<String>,
}

impl FromLua for Field {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let field = Table::from_lua(value, lua)?;
        Ok(Self {
            name: field.get("name")?,
            value: field.get::<Option<Bytes>>("value")?.map(|value| value.0),
            file: field.get("file")?,
            file_name: field.get("fileName")?,
            content_type: field.get("contentType")?,
        })
    }
}

struct Request {
    url: Url,
    method: Method,
    headers: HeaderMap,
    content: Content,
    timeout: Option<Duration>,
    max_size: u64,
}

impl Request {
    fn new(permissions: &Permissions, options: &Table) -> Result<Self, Fault> {
        let text: String = options.get("url").map_err(luau)?;
        let url = Url::parse(&text)
            .map_err(|problem| invalid(format!("{text:?} is not a URL: {problem}")))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(invalid(format!("{text:?} is not an HTTP URL")));
        }
        permissions.url(&url)?;
        let method: Option<String> = options.get("method").map_err(luau)?;
        let method =
            Method::from_bytes(method.as_deref().unwrap_or("GET").as_bytes()).map_err(invalid)?;
        let timeout: Option<f64> = options.get("timeout").map_err(luau)?;
        let timeout = timeout
            .map(Duration::try_from_secs_f64)
            .transpose()
            .map_err(invalid)?;
        let max_size: Option<u64> = options.get("maxSize").map_err(luau)?;
        Ok(Self {
            url,
            method,
            headers: read_headers(options)?,
            content: read_content(options)?,
            timeout,
            max_size: max_size.unwrap_or(MAX_BODY),
        })
    }
}

pub(super) fn read_headers(options: &Table) -> Result<HeaderMap, Fault> {
    let wanted: Option<BTreeMap<String, String>> = options.get("headers").map_err(luau)?;
    let mut headers = HeaderMap::new();
    for (name, value) in wanted.unwrap_or_default() {
        let header = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| invalid(format!("{name:?} is not a header name")))?;
        let value = HeaderValue::from_str(&value)
            .map_err(|_| invalid(format!("the value of the header {name} is not valid")))?;
        headers.insert(header, value);
    }
    Ok(headers)
}

fn read_content(options: &Table) -> Result<Content, Fault> {
    let read = || -> mlua::Result<_> {
        Ok([
            options
                .get::<Option<Bytes>>("body")?
                .map(|body| Content::Bytes(body.0)),
            options.get::<Option<_>>("form")?.map(Content::Form),
            options.get::<Option<_>>("file")?.map(Content::File),
            options.get::<Option<_>>("parts")?.map(Content::Parts),
        ])
    };
    let mut given = read().map_err(luau)?.into_iter().flatten();
    let content = given.next().unwrap_or(Content::None);
    if given.next().is_some() {
        return Err(invalid(
            "give only one of body, json, form, file, and parts",
        ));
    }
    Ok(content)
}

struct Head {
    url: String,
    status: u16,
    headers: BTreeMap<String, String>,
}

impl Head {
    fn of(response: &Response) -> Self {
        let mut headers: BTreeMap<String, String> = BTreeMap::new();
        for (name, value) in response.headers() {
            let value = String::from_utf8_lossy(value.as_bytes());
            headers
                .entry(name.to_string())
                .and_modify(|all| {
                    all.push_str(", ");
                    all.push_str(&value);
                })
                .or_insert_with(|| value.into_owned());
        }
        Self {
            url: response.url().to_string(),
            status: response.status().as_u16(),
            headers,
        }
    }

    fn table(self, lua: &Lua) -> mlua::Result<Table> {
        let head = lua.create_table()?;
        head.raw_set("url", self.url)?;
        head.raw_set("status", self.status)?;
        head.raw_set("ok", (200..300).contains(&self.status))?;
        head.raw_set("headers", self.headers)?;
        Ok(head)
    }
}

struct Whole(Head, Vec<u8>);

impl IntoLua for Whole {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let response = self.0.table(lua)?;
        response.raw_set("body", BString::from(self.1))?;
        Ok(Value::Table(response))
    }
}

struct Opened(Head, Handle<Response>);

impl IntoLua for Opened {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let stream = self.0.table(lua)?;
        stream.raw_set("handle", lua.create_userdata(self.1)?)?;
        Ok(Value::Table(stream))
    }
}

struct Handle<T>(Arc<Mutex<Option<T>>>);

impl<T> Handle<T> {
    fn new(value: T) -> Self {
        Self(Arc::new(Mutex::new(Some(value))))
    }
}

impl<T: Send + 'static> UserData for Handle<T> {}

struct Download {
    response: Response,
    file: tokio::fs::File,
    draft: Draft,
    received: u64,
}

pub(super) fn module() -> Module {
    Module::new("http", include_str!("../../luau/http.luau"), |runtime| {
        let http = Arc::new(Http {
            permissions: runtime.permissions(),
            client: OnceLock::new(),
        });
        let (stream, download) = (http.clone(), http.clone());
        Ok(Natives::new(runtime, "http")?
            .waitable("request", move |_, options: Table| {
                let http = http.clone();
                let request = Request::new(&http.permissions, &options)?;
                Ok(async move {
                    let max_size = request.max_size;
                    let response = http.send(request).await?;
                    let head = Head::of(&response);
                    Ok(Whole(head, collect(response, max_size).await?))
                })
            })?
            .waitable("open", move |_, options: Table| {
                let http = stream.clone();
                let request = Request::new(&http.permissions, &options)?;
                Ok(async move {
                    let response = http.send(request).await?;
                    Ok(Opened(Head::of(&response), Handle::new(response)))
                })
            })?
            .waitable("read", |_, handle: UserDataRef<Handle<Response>>| {
                let response = handle.0.clone();
                Ok(async move {
                    let mut response = response.lock().await;
                    let Some(open) = response.as_mut() else {
                        return Ok(None);
                    };
                    let chunk = open.chunk().await.map_err(described)?;
                    if chunk.is_none() {
                        response.take();
                    }
                    Ok(chunk.map(|chunk| BString::from(chunk.to_vec())))
                })
            })?
            .waitable("download", move |_, (options, path): (Table, String)| {
                let http = download.clone();
                let request = Request::new(&http.permissions, &options)?;
                Ok(async move { begin(&http, request, path).await.map(Handle::new) })
            })?
            .waitable("advance", |_, handle: UserDataRef<Handle<Download>>| {
                let download = handle.0.clone();
                Ok(async move {
                    let mut download = download.lock().await;
                    let Some(open) = download.as_mut() else {
                        return Err(invalid("the download has ended"));
                    };
                    let total = open.response.content_length();
                    let done = advance(open).await?;
                    let received = open.received;
                    if done && let Some(open) = download.take() {
                        open.file
                            .sync_all()
                            .await
                            .map_err(|error| Fault::io(&error, "the file"))?;
                        drop(open.file);
                        blocking(move || open.draft.keep()).await?;
                    }
                    Ok((done, received, total))
                })
            })?
            .finish())
    })
}

async fn collect(mut response: Response, max_size: u64) -> Result<Vec<u8>, Fault> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(described)? {
        if (body.len() + chunk.len()) as u64 > max_size {
            return Err(network(&format!(
                "the response is larger than {max_size} bytes"
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn begin(http: &Http, request: Request, path: String) -> Result<Download, Fault> {
    let permissions = http.permissions.clone();
    let (draft, file) = blocking(move || {
        let target = permissions.path(&path, Access::Write, Links::Follow)?;
        Draft::create(target).map_err(|error| Fault::io(&error, &path))
    })
    .await?;
    let response = http.send(request).await?;
    if !response.status().is_success() {
        return Err(network(&format!(
            "the server answered {}",
            response.status()
        )));
    }
    Ok(Download {
        response,
        file: tokio::fs::File::from_std(file),
        draft,
        received: 0,
    })
}

async fn advance(download: &mut Download) -> Result<bool, Fault> {
    let started = Instant::now();
    while started.elapsed() < PROGRESS_STEP {
        let Some(chunk) = download.response.chunk().await.map_err(described)? else {
            return Ok(true);
        };
        download
            .file
            .write_all(&chunk)
            .await
            .map_err(|error| Fault::io(&error, "the file"))?;
        download.received += chunk.len() as u64;
    }
    Ok(false)
}
