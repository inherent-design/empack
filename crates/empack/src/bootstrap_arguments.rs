//! Private parent-to-engine argument transport. No pack or mutation authority is granted.
use std::{
    ffi::{OsStr, OsString},
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpStream},
    time::Duration,
};

pub const PROTOCOL: &str = "empack-bootstrap-arguments/1";
const MAX_UNITS: usize = 524_288;
const MAX_ARGUMENTS: usize = 16_384;

pub fn receive(descriptor: Option<&OsStr>) -> io::Result<Vec<OsString>> {
    let descriptor = descriptor.and_then(OsStr::to_str).ok_or_else(invalid)?;
    let (port, nonce) = descriptor.split_once(':').ok_or_else(invalid)?;
    let port: u16 = port.parse().map_err(|_| invalid())?;
    if port == 0 || nonce.len() != 64 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut stream =
        TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(10))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    // Independent halves authenticate both endpoints. Never disclose the
    // server half to a port that may have been rebound after parent loss.
    stream.write_all(format!("{PROTOCOL} {}\n", &nonce[..32]).as_bytes())?;
    let mut ready = [0; 39];
    stream.read_exact(&mut ready)?;
    if ready.as_slice() != format!("READY {}\n", &nonce[32..]).as_bytes() {
        return Err(invalid());
    }
    decode(&mut stream)
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid bootstrap argument transfer; no command executed",
    )
}

fn word(input: &mut impl Read) -> io::Result<usize> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes) as usize)
}

fn decode(input: &mut impl Read) -> io::Result<Vec<OsString>> {
    let count = word(input)?;
    if count > MAX_ARGUMENTS {
        return Err(invalid());
    }
    let mut total = 0usize;
    let mut arguments = Vec::with_capacity(count);
    for _ in 0..count {
        let length = word(input)?;
        total = total
            .checked_add(length)
            .filter(|n| *n <= MAX_UNITS)
            .ok_or_else(invalid)?;
        let mut bytes = vec![0; length * 2];
        input.read_exact(&mut bytes)?;
        let units: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        if units.contains(&0) {
            return Err(invalid());
        }
        #[cfg(windows)]
        let argument = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&units)
        };
        #[cfg(not(windows))]
        let argument = OsString::from(String::from_utf16(&units).map_err(|_| invalid())?);
        arguments.push(argument);
    }
    let mut tail = [0];
    if input.read(&mut tail)? != 0 {
        return Err(invalid());
    }
    Ok(arguments)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(values: &[&str]) -> Vec<u8> {
        let mut b = (values.len() as u32).to_be_bytes().to_vec();
        for value in values {
            let units: Vec<_> = value.encode_utf16().collect();
            b.extend((units.len() as u32).to_be_bytes());
            for u in units {
                b.extend(u.to_be_bytes());
            }
        }
        b
    }
    #[test]
    fn argument_frames_preserve_boundaries_and_refuse_invalid_input() {
        let values = [
            "",
            "日本語 😀",
            "quoted\"value",
            "\"quoted\"",
            "C:\\tail\\",
            "${HOME}",
            "--after",
        ];
        assert_eq!(
            decode(&mut frame(&values).as_slice()).unwrap(),
            values.map(OsString::from)
        );
        for mut bad in [
            frame(&["nul\0value"]),
            frame(&["truncated"]),
            frame(&["tail"]),
            u32::MAX.to_be_bytes().to_vec(),
            [1u32.to_be_bytes(), u32::MAX.to_be_bytes()].concat(),
        ] {
            if bad == frame(&["truncated"]) {
                bad.pop();
            } else if bad == frame(&["tail"]) {
                bad.push(1);
            }
            assert!(decode(&mut bad.as_slice()).is_err());
        }
    }
    #[test]
    fn missing_or_remote_argument_descriptors_are_refused() {
        for d in [
            None,
            Some(OsStr::new("")),
            Some(OsStr::new("https://remote:22")),
            Some(OsStr::new("0:abcd")),
        ] {
            assert!(receive(d).is_err());
        }
    }
    #[test]
    fn stale_parent_endpoint_cannot_choose_arguments_or_learn_the_server_secret() {
        use std::net::TcpListener;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let descriptor = format!(
            "{}:{}{}",
            listener.local_addr().unwrap().port(),
            "a".repeat(32),
            "b".repeat(32)
        );
        let server = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut hello = Vec::new();
            loop {
                let mut byte = [0];
                peer.read_exact(&mut byte).unwrap();
                hello.push(byte[0]);
                if byte[0] == b'\n' {
                    break;
                }
            }
            // A replacement endpoint can acknowledge a connection, but does not
            // know the parent's independently random server half of the nonce.
            peer.write_all(b"READY\n").unwrap();
            let _ = peer.write_all(&frame(&["untrusted command"]));
            hello
        });
        let result = receive(Some(OsStr::new(&descriptor)));
        let hello = server.join().unwrap();
        assert!(result.is_err(), "A replacement endpoint admitted arguments");
        assert!(
            !String::from_utf8(hello).unwrap().contains(&"b".repeat(32)),
            "Client disclosed the server authentication secret"
        );
    }
    #[test]
    fn native_argument_handshake_requires_acknowledgement_and_complete_frame() {
        use std::net::TcpListener;
        let proof = format!("READY {}\n", "b".repeat(32)).into_bytes();
        for (ack, payload, success) in [
            (proof.clone(), frame(&["quoted\"value", "--next"]), true),
            (b"WRONG\n".to_vec(), frame(&["never"]), false),
            (
                format!("READY {}\n", "a".repeat(32)).into_bytes(),
                frame(&["never"]),
                false,
            ),
            (proof, vec![0, 0, 0, 1], false),
        ] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let descriptor = format!(
                "{}:{}",
                listener.local_addr().unwrap().port(),
                "a".repeat(32) + &"b".repeat(32)
            );
            let server = std::thread::spawn(move || {
                let (mut peer, _) = listener.accept().unwrap();
                peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let expected = format!("{PROTOCOL} {}\n", "a".repeat(32));
                let mut hello = vec![0; expected.len()];
                peer.read_exact(&mut hello).unwrap();
                assert_eq!(hello, expected.as_bytes());
                peer.write_all(&ack).unwrap();
                let _ = peer.write_all(&payload);
            });
            let result = receive(Some(OsStr::new(&descriptor)));
            assert_eq!(result.is_ok(), success);
            if success {
                assert_eq!(
                    result.unwrap(),
                    [OsString::from("quoted\"value"), OsString::from("--next")]
                );
            }
            server.join().unwrap();
        }
    }
}
