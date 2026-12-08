//! `unsafe`: every wrapper runs a handler of the game.

#![allow(unsafe_code)]
#![allow(clippy::too_many_arguments, reason = "a wrapper takes what the command takes")]

include!(concat!(env!("OUT_DIR"), "/natives.rs"));
