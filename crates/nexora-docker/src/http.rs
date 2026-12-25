//! HTTP/1.1 over a pipe: one request, one answer, then the end. The library
//! the other clients use only speaks over the network.

use std::io::{self, BufRead, BufReader, Read, Write};

/// Bytes of the head of an answer at most.
const MAX_HEAD: u64 = 64 * 1024;

/// An answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

/// Sends a request without a body and reads its answer, whose body is cut at
/// `limit` bytes.
pub(crate) fn exchange(
    stream: &mut (impl Read + Write),
    method: &str,
    path: &str,
    limit: usize,
) -> io::Result<Reply> {
    let request =
        format!("{method} {path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    stream.write_all(request.as_bytes())?;
    stream.flush()?;
    read(&mut BufReader::new(stream), limit)
}

fn line(from: &mut impl BufRead, left: &mut u64) -> io::Result<String> {
    let mut text = Vec::new();
    let read = from.by_ref().take(*left).read_until(b'\n', &mut text)?;
    *left -= read as u64;
    if text.pop() != Some(b'\n') {
        return Err(invalid());
    }
    if text.last() == Some(&b'\r') {
        text.pop();
    }
    String::from_utf8(text).map_err(|_| invalid())
}

fn read(from: &mut impl BufRead, limit: usize) -> io::Result<Reply> {
    let mut left = MAX_HEAD;
    let first = line(from, &mut left)?;
    let status = first
        .strip_prefix("HTTP/1.")
        .and_then(|rest| rest.split(' ').nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(invalid)?;
    let (mut length, mut chunked) = (None, false);
    loop {
        let header = line(from, &mut left)?;
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').ok_or_else(invalid)?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(value.parse::<u64>().map_err(|_| invalid())?);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = value.eq_ignore_ascii_case("chunked");
        }
    }
    let mut body = Vec::new();
    if status == 204 || status == 304 {
        return Ok(Reply { status, body });
    }
    let limit = limit as u64;
    if chunked {
        chunks(from, limit, &mut body)?;
    } else {
        let length = length.unwrap_or(u64::MAX);
        from.take(length.min(limit)).read_to_end(&mut body)?;
        if length != u64::MAX && (body.len() as u64) < length.min(limit) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(Reply { status, body })
}

fn chunks(from: &mut impl BufRead, limit: u64, body: &mut Vec<u8>) -> io::Result<()> {
    loop {
        let size = line(from, &mut MAX_HEAD.clone())?;
        let size = size.split(';').next().unwrap_or_default().trim();
        let size = u64::from_str_radix(size, 16).map_err(|_| invalid())?;
        if size == 0 {
            return Ok(());
        }
        let left = limit.saturating_sub(body.len() as u64);
        let wanted = size.min(left);
        let read = from.by_ref().take(wanted).read_to_end(body)?;
        if (read as u64) < wanted {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if wanted < size || left == size {
            // Long enough: the rest is not read.
            return Ok(());
        }
        if !line(from, &mut MAX_HEAD.clone())?.is_empty() {
            return Err(invalid());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(text: &str, limit: usize) -> io::Result<Reply> {
        read(&mut text.as_bytes(), limit)
    }

    #[test]
    fn a_body_is_read_whole_in_pieces_or_to_the_end() {
        let of = |text: &str| {
            let r = answer(text, 1000).unwrap();
            (r.status, String::from_utf8(r.body).unwrap())
        };
        assert_eq!(
            of("HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nabc"),
            (200, "ab".into())
        );
        assert_eq!(
            of("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\n\r\n"),
            (200, "abcde".into())
        );
        assert_eq!(of("HTTP/1.0 500 No\r\n\r\nabc"), (500, "abc".into()));
        assert_eq!(of("HTTP/1.1 204 No Content\r\n\r\n"), (204, String::new()));
    }

    #[test]
    fn a_long_body_is_cut_and_a_broken_answer_refused() {
        let cut = |text: &str| answer(text, 4).unwrap().body;
        assert_eq!(cut("HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabcdef"), b"abcd");
        assert_eq!(
            cut("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n"),
            b"abcd"
        );
        for wrong in [
            "",
            "hello\r\n\r\n",
            "HTTP/1.1 200 OK\r\nno header\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
        ] {
            assert!(answer(wrong, 100).is_err(), "{wrong:?}");
        }
    }

    proptest::proptest! {
        #[test]
        fn any_bytes_are_answered(bytes in proptest::collection::vec(0u8.., 0..300)) {
            let mut text = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
            text.extend(bytes);
            if let Ok(reply) = read(&mut text.as_slice(), 50) {
                proptest::prop_assert!(reply.body.len() <= 50);
            }
        }
    }
}
