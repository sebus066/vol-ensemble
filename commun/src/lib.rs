//! Code partagé par le serveur, le plugin X-Plane et le client Flight Simulator.
pub mod client;
pub mod config;
pub mod crypto;
pub mod fms;
pub mod procedures;
pub mod protocole;
pub mod suivi;

pub const PORT_DEFAUT: u16 = 24512;
