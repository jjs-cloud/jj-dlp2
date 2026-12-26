//! Text of the global settings fields while being edited.

pub(super) struct GlobalDrafts {
    pub(super) ntfy: String,
    /// A random topic has been offered in the global topic box this session.
    pub(super) ntfy_seeded: bool,
    pub(super) out: String,
    /// The global video and image player commands being typed.
    pub(super) video_player: String,
    pub(super) image_player: String,
}
