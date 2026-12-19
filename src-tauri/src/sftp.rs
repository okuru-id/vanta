//! Browse remote directories through the SSH profile's SFTP v3 subsystem.
use crate::workspace::{FileItem, Listing};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn number(data: &mut &[u8]) -> Result<u32, String> {
    let mut bytes = [0; 4];
    data.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    Ok(u32::from_be_bytes(bytes))
}
fn field<'a>(data: &mut &'a [u8]) -> Result<&'a [u8], String> {
    let len = number(data)? as usize;
    let (value, rest) = data.split_at_checked(len).ok_or("Truncated SFTP field")?;
    *data = rest;
    Ok(value)
}
/// Atribut SFTP v3 yang dipakai: (mode, ukuran, waktu ubah dalam detik Unix).
fn attributes(data: &mut &[u8]) -> Result<(u32, u64, u64), String> {
    let flags = number(data)?;
    if flags & !(0x8000000f) != 0 {
        return Err("Unknown SFTP attributes".into());
    }
    let size = if flags & 1 != 0 {
        (number(data)? as u64) << 32 | number(data)? as u64
    } else {
        0
    };
    if flags & 2 != 0 {
        number(data)?;
        number(data)?;
    }
    let mode = if flags & 4 != 0 { number(data)? } else { 0 };
    let mut modified = 0;
    if flags & 8 != 0 {
        number(data)?;
        modified = number(data)? as u64;
    }
    if flags & 0x80000000 != 0 {
        for _ in 0..number(data)? {
            field(data)?;
            field(data)?;
        }
    }
    Ok((mode, size, modified))
}

struct Client<W, R> {
    input: W,
    output: R,
    sequence: u32,
}
impl<W: Write, R: Read> Client<W, R> {
    fn packet(&mut self, payload: &[u8]) -> Result<Vec<u8>, String> {
        self.input
            .write_all(&(payload.len() as u32).to_be_bytes())
            .and_then(|_| self.input.write_all(payload))
            .and_then(|_| self.input.flush())
            .map_err(|e| e.to_string())?;
        let mut size = [0; 4];
        self.output
            .read_exact(&mut size)
            .map_err(|e| e.to_string())?;
        let len = u32::from_be_bytes(size) as usize;
        if !(5..=4 * 1024 * 1024).contains(&len) {
            return Err("Invalid SFTP packet length".into());
        }
        let mut response = vec![0; len];
        self.output
            .read_exact(&mut response)
            .map_err(|e| e.to_string())?;
        Ok(response)
    }
    fn request(&mut self, op: u8, arg: &[u8], expected: u8) -> Result<Option<Vec<u8>>, String> {
        self.request_with_tail(op, arg, expected, &[])
    }
    fn request_with_tail(&mut self, op: u8, arg: &[u8], expected: u8, tail: &[u8]) -> Result<Option<Vec<u8>>, String> {
        self.sequence += 1;
        let mut payload = vec![op];
        payload.extend(self.sequence.to_be_bytes());
        payload.extend((arg.len() as u32).to_be_bytes());
        payload.extend(arg);
        payload.extend(tail);
        let response = self.packet(&payload)?;
        let mut data = &response[1..];
        if number(&mut data)? != self.sequence {
            return Err("Unexpected SFTP response ID".into());
        }
        if response[0] == 101 {
            let code = number(&mut data)?;
            if (code == 0 && expected == 101) || (code == 1 && op == 12) {
                return Ok(None);
            }
            return Err(format!(
                "SFTP ({code}): {}",
                String::from_utf8_lossy(field(&mut data)?)
            ));
        }
        if response[0] != expected {
            return Err("Unexpected SFTP response".into());
        }
        Ok(Some(data.to_vec()))
    }
    fn init(&mut self) -> Result<(), String> {
        let version = self.packet(&[1, 0, 0, 0, 3])?;
        if version[..5] != [2, 0, 0, 0, 3] {
            return Err("SFTP v3 required".into());
        }
        Ok(())
    }
    fn realpath(&mut self, path: &str) -> Result<String, String> {
        let resolved = self
            .request(16, path.as_bytes(), 104)?
            .ok_or("Missing SFTP path")?;
        let mut data = resolved.as_slice();
        if number(&mut data)? != 1 {
            return Err("Invalid canonical path".into());
        }
        Ok(std::str::from_utf8(field(&mut data)?)
            .map_err(|e| e.to_string())?
            .to_owned())
    }
    fn read_dir(&mut self, folder: &str) -> Result<Vec<FileItem>, String> {
        let opened = self
            .request(11, folder.as_bytes(), 102)?
            .ok_or("Missing directory handle")?;
        let handle = field(&mut opened.as_slice())?.to_vec();
        let mut items = Vec::new();
        while let Some(chunk) = self.request(12, &handle, 104)? {
            let mut data = chunk.as_slice();
            let count = number(&mut data)?;
            if count == 0 {
                break;
            }
            for _ in 0..count {
                let name = field(&mut data)?;
                field(&mut data)?; // display string is server-defined
                let (mode, size, modified) = attributes(&mut data)?;
                let Ok(name) = std::str::from_utf8(name) else {
                    continue;
                };
                if name.is_empty()
                    || matches!(name, "." | "..")
                    || name.contains('/')
                    || name.chars().any(char::is_control)
                {
                    continue;
                }
                items.push(FileItem {
                    name: name.into(),
                    directory: mode & 0o170000 == 0o040000,
                    path: format!("{}/{}", folder.trim_end_matches('/'), name),
                    size,
                    modified,
                });
            }
        }
        // Tutup handle; server membatasi jumlah handle terbuka (penting saat mencari).
        let _ = self.request(4, &handle, 101);
        Ok(items)
    }
    fn list(&mut self, path: &str) -> Result<Listing, String> {
        let folder = self.realpath(path)?;
        let items = self.read_dir(&folder)?;
        let parent = folder.trim_end_matches('/').rsplit_once('/').map(|(p, _)| {
            if p.is_empty() {
                "/".into()
            } else {
                p.into()
            }
        });
        Ok(Listing {
            path: folder,
            parent,
            items,
        })
    }
    fn search(&mut self, path: &str, query: &str) -> Result<Vec<FileItem>, String> {
        let root = self.realpath(path)?;
        crate::workspace::walk(root, query, |dir| self.read_dir(dir))
    }
}

type Session = Client<std::process::ChildStdin, std::process::ChildStdout>;

/// Buka satu sesi SFTP, jalankan `f`, lalu tutup; pesan stderr ssh ikut di error.
fn session<T>(mut cmd: Command, f: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, String> {
    let mut child = cmd
        .arg("sftp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stderr = child.stderr.take().unwrap();
    let messages = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = stderr.by_ref().take(16384).read_to_end(&mut s);
        s
    });
    let mut client = Client {
        input: child.stdin.take().unwrap(),
        output: child.stdout.take().unwrap(),
        sequence: 0,
    };
    let result = client.init().and_then(|_| f(&mut client));
    drop(client);
    if result.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let msg = messages.join().unwrap_or_default();
    result.map_err(|e| {
        if msg.is_empty() {
            e
        } else {
            format!("{e}: {}", String::from_utf8_lossy(&msg).trim())
        }
    })
}
pub fn browse(cmd: Command, path: &str) -> Result<Listing, String> {
    session(cmd, |c| c.list(if path.is_empty() { "." } else { path }))
}
pub fn search(cmd: Command, path: &str, query: &str) -> Result<Vec<FileItem>, String> {
    session(cmd, |c| c.search(if path.is_empty() { "." } else { path }, query))
}

pub fn modify(cmd: Command, op: &str, path: &str, destination: &str, directory: bool) -> Result<(), String> {
    let (opcode, tail) = match op {
        "sftp_mkdir" => (14, vec![0; 4]), // empty ATTRS
        "sftp_delete" => (if directory { 15 } else { 13 }, Vec::new()),
        "sftp_rename" => {
            let mut tail = (destination.len() as u32).to_be_bytes().to_vec();
            tail.extend(destination.as_bytes());
            (18, tail)
        }
        _ => return Err("Invalid SFTP operation".into()),
    };
    session(cmd, |c| c.request_with_tail(opcode, path.as_bytes(), 101, &tail).map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rename_encodes_both_names_and_checks_status() {
        for code in [0u32, 3] {
            let mut reply = vec![0,0,0,13,101,0,0,0,1];
            reply.extend(code.to_be_bytes());
            reply.extend([0;4]);
            let mut client = Client {input:Vec::new(),output:reply.as_slice(),sequence:0};
            let status = client.request_with_tail(18, b"a", 101, &[0,0,0,1,b'b']);
            assert_eq!(status.is_ok(),code==0);
            assert_eq!(client.input, [0,0,0,15,18,0,0,0,1,0,0,0,1,b'a',0,0,0,1,b'b']);
        }
    }
}
