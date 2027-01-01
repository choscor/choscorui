use crate::fault::{Fault, Kind};
use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::ServerName;
use rustls_platform_verifier::BuilderVerifierExt;
use std::error::Error;
use std::io;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

pub(super) const CONNECT_LIMIT: Duration = Duration::from_secs(30);

pub(super) trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}

pub(super) fn tls() -> Result<Arc<ClientConfig>, Fault> {
    static SHARED: OnceLock<Result<Arc<ClientConfig>, String>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
                .with_safe_default_protocol_versions()
                .and_then(BuilderVerifierExt::with_platform_verifier)
                .map(|builder| Arc::new(builder.with_no_client_auth()))
                .map_err(|error| error.to_string())
        })
        .clone()
        .map_err(|error| Fault::new(Kind::System, error))
}

pub(super) async fn dial(host: &str, port: u16, secure: bool) -> Result<Box<dyn Duplex>, Fault> {
    let connect = async {
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        let stream = TcpStream::connect((bare, port)).await.map_err(problem)?;
        stream.set_nodelay(true).map_err(problem)?;
        if !secure {
            return Ok(Box::new(stream) as Box<dyn Duplex>);
        }
        let name = ServerName::try_from(bare.to_owned())
            .map_err(|_| Fault::new(Kind::Invalid, format!("{host:?} is not a host name")))?;
        let stream = TlsConnector::from(tls()?)
            .connect(name, stream)
            .await
            .map_err(problem)?;
        Ok(Box::new(stream) as Box<dyn Duplex>)
    };
    tokio::time::timeout(CONNECT_LIMIT, connect)
        .await
        .map_err(|_| Fault::new(Kind::Timeout, format!("{host}:{port} did not answer")))?
}

pub(super) fn problem(error: io::Error) -> Fault {
    let kind = match error.kind() {
        io::ErrorKind::TimedOut => Kind::Timeout,
        _ => Kind::Network,
    };
    Fault::new(kind, error.to_string())
}

pub(super) fn explain(error: &(dyn Error + 'static)) -> Fault {
    let mut messages = Vec::new();
    let mut cause = Some(error);
    while let Some(error) = cause {
        if let Some(fault) = error.downcast_ref::<Fault>() {
            return fault.clone();
        }
        messages.push(error.to_string());
        cause = error.source();
    }
    messages.dedup();
    Fault::new(Kind::Network, messages.join(": "))
}
