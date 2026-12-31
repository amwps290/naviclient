mod config;
mod equalizer;
mod listening;
mod lyric_timing;
mod media;
pub(crate) mod network;
mod playback;
mod preferences;
mod queue;
mod server;
mod shortcuts;
mod sort;
pub(crate) mod source;

pub use config::{Config, ServerProfile};
pub use equalizer::{CustomEqPreset, EqSettings};
pub use listening::{ListeningEvent, ListeningHistory};
#[cfg(test)]
pub use media::ReplayGainTags;
pub use media::{
    Album, Artist, BilibiliPart, FavoriteKey, FavoriteKind, Favorites, FolderItem, FolderListing,
    Genre, LyricLine, LyricSegment, Lyrics, Playlist, SearchResults, Song, WordTimedLine,
};
pub use playback::{
    PlayModes, PlaybackId, PlaybackMode, RepeatMode, TranscodingQuality, VolumeNormalization,
};
pub use preferences::{LanguagePreference, SongListDensity, ThemePreference};
pub use queue::{PlaybackQueue, PlaybackSession, QueueEntry, QueueEntryId, QueueOrigin};
pub use server::{CapabilitySupport, OpenSubsonicExtension, ServerCapabilities, ServerInfo};
pub use shortcuts::{GlobalShortcutSettings, ShortcutAction, ShortcutSettings};
pub use sort::{AlbumSort, ArtistSort};

#[cfg(test)]
mod tests;
