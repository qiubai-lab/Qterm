//! Implements the X Input Method (XIM) protocol.
//!
//! XIM is the input method framework used for X11 applications. To clarify, it provides
//! a strategy for users of non-English keyboard to type symbols using only keys that are
//! available on the keyboard. XIM involves two processes. One is the server, which waits
//! for keyboard input in order to compose it into a symbol. The other is the client, which
//! is usually a normal X11 application that waits for and acts on XIM events.
//!
//! Qterm builds only the X11rb client. See README.md for the local changes.

#![no_std]
#![allow(clippy::uninlined_format_args, clippy::too_many_arguments)]
#![forbid(unsafe_code, future_incompatible)]

extern crate alloc;
extern crate std;

mod client;
pub mod x11rb;

pub use crate::client::{Client, ClientError, ClientHandler};

pub type AHashMap<K, V> = hashbrown::HashMap<K, V, ahash::RandomState>;
pub use xim_parser::*;

#[allow(non_snake_case, dead_code)]
struct Atoms<Atom> {
    XIM_SERVERS: Atom,
    LOCALES: Atom,
    TRANSPORT: Atom,
    XIM_XCONNECT: Atom,
    XIM_PROTOCOL: Atom,
}

impl<Atom> Atoms<Atom> {
    #[allow(unused)]
    pub fn new<E, F>(f: F) -> Result<Self, E>
    where
        F: Fn(&'static str) -> Result<Atom, E>,
    {
        Ok(Self {
            XIM_SERVERS: f("XIM_SERVERS")?,
            LOCALES: f("LOCALES")?,
            TRANSPORT: f("TRANSPORT")?,
            XIM_XCONNECT: f("_XIM_XCONNECT")?,
            XIM_PROTOCOL: f("_XIM_PROTOCOL")?,
        })
    }

    #[allow(unused)]
    pub fn new_null<E, F>(f: F) -> Result<Self, E>
    where
        F: Fn(&'static str) -> Result<Atom, E>,
    {
        Ok(Self {
            XIM_SERVERS: f("XIM_SERVERS\0")?,
            LOCALES: f("LOCALES\0")?,
            TRANSPORT: f("TRANSPORT\0")?,
            XIM_XCONNECT: f("_XIM_XCONNECT\0")?,
            XIM_PROTOCOL: f("_XIM_PROTOCOL\0")?,
        })
    }
}
