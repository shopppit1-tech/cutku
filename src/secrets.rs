//! API key disimpan di brankas sistem (Windows Credential Manager, Android Keystore), tidak pernah di file setelan.
pub use crate::sistem::{secret_delete as delete, secret_load as load, secret_save as save};
