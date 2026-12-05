//! Core of the deck controller: device access, programming protocol, input decoding.
//! Shared by the debug tool and the main app.
//!
//! Cœur du contrôleur du deck : accès au périphérique, protocole de programmation, décodage des entrées.
//! Partagé entre l'outil de debug et l'application principale.

pub mod device;
pub mod firmware;
pub mod lang;
pub mod mapping;
pub mod model;
pub mod protocol;
pub mod rawinput;

pub use hidapi;
pub use model::{Control, KnobAction};
