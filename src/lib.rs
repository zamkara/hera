//! Claude Code sessions in Telegram. One topic is one session.
pub mod claude;
pub mod files;
pub mod hera;
pub mod link;
pub mod places;
pub mod setup;
pub mod telegram;
pub mod terminal;
pub mod tidy;
pub mod words;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A name that never comes back.
pub fn unique() -> Result<String> {
    Ok(format!("{:016x}{:016x}", getrandom::u64()?, getrandom::u64()?))
}
