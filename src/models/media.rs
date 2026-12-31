use super::source::{MediaKey, SourceId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FavoriteKind {
    Artist,
    Album,
    Song,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FavoriteKey {
    pub kind: FavoriteKind,
    pub id: String,
}

impl FavoriteKey {
    pub fn new(kind: FavoriteKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub album_count: Option<i32>,
    #[serde(default)]
    pub cover_art: Option<String>,
}

/// Subsonic `getGenres` 返回的流派条目。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Genre {
    pub value: String,
    #[serde(default)]
    pub song_count: Option<i64>,
    #[serde(default)]
    pub album_count: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub song_count: Option<i32>,
    #[serde(default)]
    pub duration: Option<i32>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    /// Filled by the source adapter; remote IDs retain their protocol meaning.
    /// Legacy payloads are bound to their owner when restored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceId>,
    pub id: String,
    pub title: String,
    /// Bilibili video/collection context; multi-part tracks use the part title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bilibili_part: Option<BilibiliPart>,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub album_id: Option<String>,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub artist_id: Option<String>,
    /// Subsonic song genre; used as an explainable fallback when a server
    /// cannot return similarity-based radio candidates.
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub track: Option<i32>,
    /// 碟号（Subsonic `discNumber`）；多碟专辑按（碟号，曲目号）排序。
    #[serde(default)]
    pub disc: Option<i32>,
    #[serde(default)]
    pub duration: Option<i32>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default)]
    pub bit_rate: Option<i32>,
    #[serde(default)]
    pub size: Option<i64>,
    #[serde(default)]
    pub path: Option<String>,
    /// ReplayGain 曲目增益（dB）；扁平字段，兼容只发扁平键的服务器。
    #[serde(
        default,
        alias = "replayGainTrack",
        deserialize_with = "deserialize_optional_f32"
    )]
    pub replay_gain_track_gain: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_optional_f32")]
    pub replay_gain_track_peak: Option<f32>,
    #[serde(
        default,
        alias = "replayGainAlbum",
        deserialize_with = "deserialize_optional_f32"
    )]
    pub replay_gain_album_gain: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_optional_f32")]
    pub replay_gain_album_peak: Option<f32>,
    /// Navidrome 0.64+/OpenSubsonic 把响度作为嵌套对象下发：
    /// `"replayGain": {"trackGain": -8.64, "albumGain": -8.64, ...}`。
    /// 只认扁平键会让这份数据整个丢掉，回退成"没有任何标签"。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_gain: Option<ReplayGainTags>,
}

/// OpenSubsonic 嵌套形式的 ReplayGain 元数据。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayGainTags {
    #[serde(default, deserialize_with = "deserialize_optional_f32")]
    pub track_gain: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_optional_f32")]
    pub track_peak: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_optional_f32")]
    pub album_gain: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_optional_f32")]
    pub album_peak: Option<f32>,
}

impl Song {
    /// 曲目增益：扁平键优先，其次嵌套对象。
    pub fn track_gain_db(&self) -> Option<f32> {
        self.replay_gain_track_gain
            .or_else(|| self.replay_gain.and_then(|tags| tags.track_gain))
            .filter(|gain| gain.is_finite())
    }

    pub fn track_peak(&self) -> Option<f32> {
        self.replay_gain_track_peak
            .or_else(|| self.replay_gain.and_then(|tags| tags.track_peak))
    }

    pub fn album_gain_db(&self) -> Option<f32> {
        self.replay_gain_album_gain
            .or_else(|| self.replay_gain.and_then(|tags| tags.album_gain))
            .filter(|gain| gain.is_finite())
    }

    pub fn album_peak(&self) -> Option<f32> {
        self.replay_gain_album_peak
            .or_else(|| self.replay_gain.and_then(|tags| tags.album_peak))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BilibiliPart {
    pub bvid: String,
    pub cid: u64,
    pub index: u32,
    pub count: u32,
    pub title: String,
    pub uploader: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub video_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub collection_title: String,
}

impl Song {
    /// Also upgrades saved tracks whose primary title was the video title.
    pub(crate) fn normalize_bilibili_title(&mut self) {
        let Some(part) = &mut self.bilibili_part else {
            return;
        };
        if part.video_title.is_empty() {
            part.video_title.clone_from(&self.title);
        }
        if part.count > 1 && !part.title.trim().is_empty() {
            self.title.clone_from(&part.title);
        }
    }

    /// Video or collection context, with numbering only within a multi-part BV.
    pub(crate) fn bilibili_subtitle(&self) -> Option<String> {
        let part = self.bilibili_part.as_ref()?;
        let context = if part.count > 1
            && !part.video_title.trim().is_empty()
            && part.video_title != self.title
        {
            Some(part.video_title.as_str())
        } else {
            Some(part.collection_title.as_str())
                .filter(|title| !title.trim().is_empty() && *title != self.title)
        };
        if part.count > 1 {
            let position = format!("P{}/{}", part.index, part.count);
            Some(match context {
                Some(title) => format!("{title} · {position}"),
                None => position,
            })
        } else {
            context.map(str::to_string)
        }
    }

    pub fn media_key(&self) -> Option<MediaKey> {
        self.source
            .clone()
            .map(|source| MediaKey::new(source, &self.id))
    }

    /// Only explicit owners establish a mix. Legacy payloads are bound when
    /// restored from a source-specific session, never by their remote IDs.
    pub(crate) fn has_mixed_sources<'a>(songs: impl IntoIterator<Item = &'a Self>) -> bool {
        let mut owners = songs.into_iter().filter_map(|song| song.source.as_ref());
        let Some(first) = owners.next() else {
            return false;
        };
        owners.any(|owner| owner != first)
    }

    pub fn belongs_to(&self, source: &SourceId) -> bool {
        self.source.as_ref().is_none_or(|owner| owner == source)
    }
}

#[cfg(test)]
mod tests;

/// 容错解析可选的 f32 字段：接受数字或字符串，其他情况返回 None。
fn deserialize_optional_f32<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| match value {
        serde_json::Value::Number(number) => number.as_f64().map(|n| n as f32),
        serde_json::Value::String(text) => text.parse::<f32>().ok(),
        _ => None,
    }))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub song_count: Option<i32>,
    #[serde(default)]
    pub duration: Option<i32>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub public: Option<bool>,
    #[serde(default)]
    pub cover_art: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
}

#[derive(Clone, Debug, Default)]
pub struct Favorites {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
}

/// Subdirectory entry inside a folder browse view.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub song_count: Option<usize>,
}

/// Direct children (subfolders + tracks) of one directory in a music source.
#[derive(Clone, Debug, Default)]
pub struct FolderListing {
    pub id: String,
    pub name: String,
    pub folders: Vec<FolderItem>,
    pub songs: Vec<Song>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    pub display_artist: Option<String>,
    pub display_title: Option<String>,
    pub lines: Vec<LyricLine>,
}

impl Lyrics {
    pub fn has_word_timing(&self) -> bool {
        self.lines.iter().any(|line| line.word_timing.is_some())
    }

    pub fn is_synced(&self) -> bool {
        self.lines.iter().any(|line| line.start_ms.is_some())
    }

    pub fn active_line_index(&self, position: std::time::Duration) -> Option<usize> {
        let position_ms = u64::try_from(position.as_millis()).unwrap_or(u64::MAX);
        self.lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, line)| {
                line.start_ms.is_some_and(|start| start <= position_ms)
                    && line.end_ms.is_none_or(|end| {
                        position_ms < end || line.start_ms == Some(end) && position_ms == end
                    })
            })
            .map(|(index, _)| index)
    }

    /// Keep the most recently started visible row emphasized between vocal
    /// cues. End times still govern vocal/word timing, but should not collapse
    /// the display or move its scroll anchor during a pause or instrumental.
    pub fn display_line_index(&self, position: std::time::Duration) -> Option<usize> {
        let position_ms = u64::try_from(position.as_millis()).unwrap_or(u64::MAX);
        self.lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, line)| {
                line.start_ms.is_some_and(|start| start <= position_ms)
                    && (!line.text.trim().is_empty()
                        || line
                            .word_timing
                            .as_ref()
                            .is_some_and(|words| !words.text.trim().is_empty()))
            })
            .map(|(index, _)| index)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LyricLine {
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
    pub text: String,
    /// 其他语言变体中按时间戳就近匹配到的翻译行；无可用变体时为 None。
    pub translation: Option<String>,
    pub word_timing: Option<WordTimedLine>,
}

/// Ranges address the exact UTF-8 text, using Rust's half-open convention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricSegment {
    pub text_range: std::ops::Range<usize>,
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}

/// A main vocal layer may have different text from the combined fallback line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordTimedLine {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: Option<u64>,
    pub segments: Vec<LyricSegment>,
}
