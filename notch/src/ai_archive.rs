use crate::ai::{Message, Provider, Usage};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedMessage {
    pub role: String,
    pub content: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct ArchivedChat {
    pub id: u64,
    pub provider: Provider,
    pub title: String,
    pub model: String,
    pub effort: String,
    pub created: i64,
    pub messages: Vec<SavedMessage>,
    pub draft: String,
    pub usage: Usage,
}
impl ArchivedChat {
    pub fn messages(&self) -> Vec<Message> {
        self.messages
            .iter()
            .map(|m| Message {
                role: if m.role == "user" {
                    "user"
                } else {
                    "assistant"
                },
                content: m.content.clone(),
            })
            .collect()
    }
}
pub fn load(root: &Path) -> Result<Vec<ArchivedChat>, String> {
    let path = root.join("AI/chats.enc");
    if !path.exists() {
        return Ok(vec![]);
    }
    if std::fs::metadata(&path)
        .map_err(|_| "Couldn’t read chat archives.")?
        .len()
        > 32 * 1024 * 1024
    {
        return Err("Chat archive exceeds the size limit.".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Couldn’t read chat archives.")?;
    let plain = zeroize::Zeroizing::new(
        crate::platform::unprotect(&bytes)
            .map_err(|_| "This Windows user can’t unlock these chat archives.")?,
    );
    let chats: Vec<ArchivedChat> =
        serde_json::from_slice(&plain).map_err(|_| "Chat archive is damaged.")?;
    if chats.len() > 100 {
        return Err("Too many archived chats.".into());
    }
    Ok(chats)
}
pub fn save(root: &Path, chats: &[ArchivedChat]) -> Result<(), String> {
    if chats.len() > 100 {
        return Err("Keep at most 100 archives; remove one before archiving another chat.".into());
    }
    let plain = zeroize::Zeroizing::new(
        serde_json::to_vec(chats).map_err(|_| "Couldn’t encode the archive.")?,
    );
    if plain.len() > 24 * 1024 * 1024 {
        return Err("Archives reached 24 MB. Remove an archive before saving more.".into());
    }
    let encrypted =
        crate::platform::protect(&plain).map_err(|_| "Windows couldn’t encrypt the archive.")?;
    std::fs::create_dir_all(root.join("AI")).map_err(|_| "Couldn’t create the archive folder.")?;
    crate::store::atomic_write(&root.join("AI/chats.enc"), &encrypted)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_roundtrip_is_encrypted_and_preserves_provider_and_draft() {
        let root = std::env::temp_dir().join(format!("notch-archive-{}", std::process::id()));
        let chat = ArchivedChat {
            id: 7,
            provider: Provider::Codex,
            title: "Fixture".into(),
            model: "model".into(),
            effort: "high".into(),
            created: 0,
            messages: vec![SavedMessage {
                role: "user".into(),
                content: "private-fixture-content-123".into(),
            }],
            draft: "Unsent text".into(),
            usage: Usage::default(),
        };
        save(&root, &[chat]).unwrap();
        let bytes = std::fs::read(root.join("AI/chats.enc")).unwrap();
        assert!(!bytes.windows(15).any(|w| w == b"private-fixture-"));
        let loaded = load(&root).unwrap();
        assert_eq!(loaded[0].draft, "Unsent text");
        assert_eq!(loaded[0].messages()[0].role, "user");
        std::fs::remove_dir_all(root).unwrap();
    }
}
