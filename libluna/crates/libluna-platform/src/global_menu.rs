//! Client-side Global Menu publisher for `libluna-platform`.
//!
//! Lazily connects to Selene's `$XDG_RUNTIME_DIR/luna-menu` socket, publishes
//! the wire-encoded [`libluna_core::GlobalMenu`] (deduplicated so per-frame calls
//! cost zero syscalls when unchanged), and receives `activate\t<action_id>` lines
//! on the main `calloop` loop to enqueue [`libluna_core::Event::MenuAction`].

use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::{Interest, LoopHandle, Mode, PostAction, RegistrationToken};
use libluna_core::global_menu::socket_path;

/// Minimum interval between reconnect attempts when `luna-menu` is not available.
const RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// Non-blocking Global Menu socket client owned by `window::App`.
pub(crate) struct GlobalMenuClient {
    writer: Option<UnixStream>,
    token: Option<RegistrationToken>,
    last_wire: Option<String>,
    retry_at: Option<Instant>,
}

impl Default for GlobalMenuClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalMenuClient {
    pub fn new() -> Self {
        Self {
            writer: None,
            token: None,
            last_wire: None,
            retry_at: None,
        }
    }

    /// Publishes a wire-encoded menu string; no-ops if identical and still connected.
    pub fn publish<T: 'static>(
        &mut self,
        wire: &str,
        loop_handle: &LoopHandle<'static, T>,
        on_activate: impl Fn(&mut T, String) + 'static,
        on_disconnect: impl Fn(&mut T) + 'static,
    ) {
        if self.writer.is_some() && self.last_wire.as_deref() == Some(wire) {
            return;
        }
        if self.writer.is_none() && !self.connect(loop_handle, on_activate, on_disconnect) {
            // Remember the desired wire so a reconnect attempt later publishes it.
            self.last_wire = Some(wire.to_owned());
            return;
        }
        let line = format!("publish\t{wire}\n");
        if let Some(stream) = &mut self.writer {
            if write_nonblocking(stream, line.as_bytes()).is_err() {
                self.disconnect(loop_handle);
                self.last_wire = Some(wire.to_owned());
                return;
            }
            self.last_wire = Some(wire.to_owned());
        }
    }

    /// Unpublishes the current menu (if any).
    pub fn clear<T: 'static>(&mut self, loop_handle: &LoopHandle<'static, T>) {
        self.last_wire = None;
        if let Some(stream) = &mut self.writer {
            if write_nonblocking(stream, b"clear\n").is_err() {
                self.disconnect(loop_handle);
            }
        }
    }

    /// Called by the calloop reader when the broker closes the connection.
    pub fn mark_disconnected(&mut self) {
        self.writer = None;
        self.token = None;
        self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
    }

    fn disconnect<T: 'static>(&mut self, loop_handle: &LoopHandle<'static, T>) {
        self.writer = None;
        if let Some(token) = self.token.take() {
            loop_handle.remove(token);
        }
        self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
    }

    fn connect<T: 'static>(
        &mut self,
        loop_handle: &LoopHandle<'static, T>,
        on_activate: impl Fn(&mut T, String) + 'static,
        on_disconnect: impl Fn(&mut T) + 'static,
    ) -> bool {
        if let Some(until) = self.retry_at {
            if Instant::now() < until {
                return false;
            }
        }
        let Some(path) = socket_path() else {
            self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
            return false;
        };
        let Ok(stream) = UnixStream::connect(&path) else {
            self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
            return false;
        };
        if stream.set_nonblocking(true).is_err() {
            self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
            return false;
        }
        let Ok(reader) = stream.try_clone() else {
            self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
            return false;
        };
        let buffer = Rc::new(RefCell::new(Vec::<u8>::with_capacity(256)));
        let token = loop_handle.insert_source(
            Generic::new(reader, Interest::READ, Mode::Level),
            move |_, stream, state| {
                let stream = unsafe { stream.get_mut() };
                let mut buffer = buffer.borrow_mut();
                let mut chunk = [0u8; 1024];
                match stream.read(&mut chunk) {
                    Ok(0) => {
                        on_disconnect(state);
                        return Ok(PostAction::Remove);
                    }
                    Ok(n) => {
                        buffer.extend_from_slice(&chunk[..n]);
                        while let Some(pos) = buffer.iter().position(|&b| b == b'\n') {
                            let line: Vec<u8> = buffer.drain(..=pos).collect();
                            if let Ok(text) = std::str::from_utf8(&line) {
                                let trimmed = text.trim_end_matches(['\r', '\n']);
                                if let Some(action_id) = trimmed.strip_prefix("activate\t") {
                                    if !action_id.is_empty() {
                                        on_activate(state, action_id.to_owned());
                                    }
                                }
                            }
                        }
                    }
                    Err(ref err) if err.kind() == io::ErrorKind::WouldBlock => {}
                    Err(_) => {
                        on_disconnect(state);
                        return Ok(PostAction::Remove);
                    }
                }
                Ok(PostAction::Continue)
            },
        );
        match token {
            Ok(token) => {
                self.writer = Some(stream);
                self.token = Some(token);
                self.retry_at = None;
                true
            }
            Err(_) => {
                self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
                false
            }
        }
    }
}

fn write_nonblocking(stream: &mut UnixStream, bytes: &[u8]) -> io::Result<()> {
    match stream.write_all(bytes) {
        Ok(()) => Ok(()),
        Err(ref err) if err.kind() == io::ErrorKind::WouldBlock => Ok(()),
        Err(err) => Err(err),
    }
}
