use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{SocketAddr, TcpListener};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Replies to one request and returns its request line and headers through the thread handle.
pub(super) fn capture_request(body: &str) -> (SocketAddr, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(err) if err.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(err) => panic!("failed to accept test request: {err}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&stream);
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            assert_ne!(
                reader.read_line(&mut request).unwrap(),
                0,
                "incomplete headers"
            );
        }
        stream.write_all(response.as_bytes()).unwrap();
        request
    });
    (addr, handle)
}

#[track_caller]
pub(super) fn assert_object_tags(request: &str, expected: Option<&str>) {
    let mut headers = request
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'));
    let mut tags = headers
        .clone()
        .filter(|(name, _)| name.eq_ignore_ascii_case("x-amz-tagging"))
        .map(|(_, value)| value.trim());
    assert_eq!(tags.next(), expected);
    assert_eq!(tags.next(), None);

    let (_, auth) = headers
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        .expect("missing Authorization header");
    let (_, signed) = auth.split_once("SignedHeaders=").unwrap();
    let (signed, _) = signed.split_once(',').unwrap();
    assert_eq!(
        signed.split(';').any(|name| name == "x-amz-tagging"),
        expected.is_some()
    );
}
