use rune_http::{Client, ClientConfig, Error, ProxyConfig, Request, Response};
use rune_json::{ParseOptions, Value, json, parse_owned_with, to_vec};
use std::time::Duration;

pub fn send(request: Request) -> Result<Response, Error> {
    let client = Client::with_config(
        ClientConfig::new()
            .proxy(ProxyConfig::None)
            .timeout(Some(Duration::from_secs(10))),
    );
    #[cfg(target_os = "macos")]
    let client = client.with_tls(std::sync::Arc::new(mac::Tls));
    client.send(&request)
}

pub fn json(request: Request) -> Option<Value> {
    let response = send(request).ok()?;
    if !matches!(response.status(), 200 | 201) {
        return None;
    }
    body(response)
}

pub(super) fn body(response: Response) -> Option<Value> {
    decode(&response.read_to_end_limited(64 * 1024).ok()?)
}

pub enum Reply {
    Data(Value),
    Unauthorized,
    ServerUnavailable,
    Unavailable,
    Failed,
}

fn transport_error(error: Error) -> Reply {
    use std::io::ErrorKind::{
        BrokenPipe, ConnectionAborted, ConnectionReset, NotConnected, UnexpectedEof,
    };
    match error {
        Error::Connect(_) | Error::Dns(_) | Error::Tls(_) => Reply::ServerUnavailable,
        Error::InvalidResponse(message)
            if message == "unexpected EOF while reading response headers" =>
        {
            Reply::ServerUnavailable
        }
        Error::Io(err)
            if matches!(
                err.kind(),
                BrokenPipe | ConnectionAborted | ConnectionReset | NotConnected | UnexpectedEof
            ) =>
        {
            Reply::ServerUnavailable
        }
        Error::Timeout(_) => Reply::Unavailable,
        _ => Reply::Failed,
    }
}

pub fn call(
    name: &str,
    grant: &super::oauth::Grant,
    id: u64,
    tool: &str,
    arguments: Value,
) -> Reply {
    const VERSION: &str = "2026-07-28";
    let request = json!({
        "jsonrpc":"2.0", "id":id, "method":"tools/call",
        "params":{"name":tool, "arguments":arguments, "_meta":{
            "io.modelcontextprotocol/protocolVersion":VERSION,
            "io.modelcontextprotocol/clientCapabilities":{},
            "io.modelcontextprotocol/clientInfo":{"name":name, "version":env!("CARGO_PKG_VERSION")}
        }}
    });
    let Ok(data) = to_vec(&request) else {
        return Reply::Failed;
    };
    let request = Request::post(grant.server.address())
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Method", "tools/call")
        .header("MCP-Name", tool)
        .header("MCP-Protocol-Version", VERSION)
        .header("Authorization", format!("Bearer {}", grant.token))
        .body(data);
    let response = match send(request) {
        Ok(response) => response,
        Err(error) => return transport_error(error),
    };
    if response.status() == 401
        || response
            .header("www-authenticate")
            .is_some_and(|s| s.contains("error=\"invalid_token\""))
    {
        return Reply::Unauthorized;
    }
    if matches!(response.status(), 502..=504) {
        return Reply::Unavailable;
    }
    if response.status() != 200 {
        return Reply::Failed;
    }
    let bytes = match response.read_to_end_limited(4 << 20) {
        Ok(bytes) => bytes,
        Err(error) => return transport_error(error),
    };
    let Some(mut data) = decode(&bytes) else {
        return Reply::Failed;
    };
    let answered = data["jsonrpc"].as_str() == Some("2.0")
        && data["id"].as_u64() == Some(id)
        && data["result"]["isError"].as_bool() != Some(true);
    match data
        .get_mut("result")
        .and_then(|result| result.remove("structuredContent"))
    {
        Some(content) if answered && content.is_object() => Reply::Data(content),
        _ => Reply::Failed,
    }
}

pub fn decode(bytes: &[u8]) -> Option<Value> {
    parse_owned_with(
        std::str::from_utf8(bytes).ok()?,
        ParseOptions::new().reject_duplicate_keys(true),
    )
    .ok()
}

#[cfg(target_os = "macos")]
mod mac {
    use rune_http::{IoStream, TlsConnector};
    use security_framework::secure_transport::{ClientBuilder, SslProtocol, SslStream};
    use std::{
        io::{self, Read, Write},
        time::Duration,
    };

    pub struct Tls;
    struct Stream(SslStream<Box<dyn IoStream>>);

    impl TlsConnector for Tls {
        fn connect(
            &self,
            host: &str,
            stream: Box<dyn IoStream>,
        ) -> rune_http::Result<Box<dyn IoStream>> {
            let stream = ClientBuilder::new()
                .protocol_min(SslProtocol::TLS12)
                .handshake(host, stream)
                .map_err(|_| rune_http::Error::Tls("TLS handshake failed".into()))?;
            Ok(Box::new(Stream(stream)))
        }
    }

    impl Read for Stream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }

    impl Write for Stream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    impl IoStream for Stream {
        fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
            self.0.get_mut().set_read_timeout(timeout)
        }

        fn set_write_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
            self.0.get_mut().set_write_timeout(timeout)
        }
    }
}
