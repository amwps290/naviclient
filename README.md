# Navidrome Client

A native Rust GUI client for [Navidrome](https://www.navidrome.org) using the
Subsonic API. It uses the official [`gpui-kit`](https://github.com/longbridge/gpui-kit)
framework for the interface and
`rodio` for audio playback, so there is no Tauri, Flutter, WebView, or
JavaScript runtime.

## Features

- Subsonic authentication with the standard `u/t/s` token flow
- OpenSubsonic capability discovery after connection: server type, server and
  protocol versions, and supported extension versions are shown in Settings.
  Servers without the discovery endpoint remain fully usable in Subsonic
  compatibility mode, and the probe never blocks the ordinary connection. The
  `OpenSubsonicProvider` keeps per-feature supported / unsupported / unknown
  capabilities for structured lyrics, discovery, playback reporting, indexed
  queues, advanced transcoding, internet radio, and podcasts. Structured lyrics
  already use this matrix to avoid known-unsupported requests without regressing
  servers whose capabilities cannot be probed.
- Multiple saved servers with one-click switching: the sidebar shows which
  library you are browsing and the Settings page lists every server with its
  address and account. Switching the browsing source keeps the current music
  and queue playing. Starting music from another source saves the outgoing
  session and commits the new queue after the audio command is accepted.
  When browsing and playback differ, the player identifies the track's source;
  hover the title to see both libraries. The queue drawer shows the current
  queue, including a separate label for mixed queues. Adding tracks from a
  different library or choosing Play next edits that source's **saved queue**,
  not the live one. The notification names the destination and track count;
  playback and the current queue stay unchanged.
  To favorite the playing track, browse its source first. The heart button and
  the favorite shortcut (`Ctrl+L` by default) are available only when that
  source supports song favorites. A delayed click cannot write to another source.
  Server state is fully isolated per entry:
  play queue and position, measured loudness, genre cache, and cover cache each
  get their own namespace, so two servers with colliding song/cover ids can
  never see each other's data. Legacy single-server configs and caches are
  migrated automatically on first launch. Passwords are kept in the system
  credential store when available (Windows Credential Manager; platforms
  without a backend keep using the config file and a note in Settings shows
  the current mode). Removing a server asks whether to also delete its local
  data (saved session, loudness and genre caches, stored credential)
- Offline favorites and play counts are queued per source. Reconnecting to that
  source or refreshing its library retries pending operations. Settings → Playback
  shows pending and failed counts and offers a manual retry. Unconfirmed play
  counts (e.g. a lost reply or interrupted submission) are never retried
  automatically: **Resend one** can double-count a play. If a local save fails,
  keep the app open and retry saving before exiting.
- Offline Home shows downloaded albums rather than presenting the same music
  as listening history and recommendations. Empty offline sections explain
  whether the source has any downloads and offer **Go online**. Album, artist
  and playlist playback from library cards uses downloaded tracks in offline
  mode. Server playlist edits are blocked: downloaded tracks may be only a
  subset of the original playlist. Switching modes clears the search snapshot
  without automatically submitting the draft to a server.
- Home, artists, albums, playlists, and search views. Filtering search results to
  artists or albums clears the hidden song selection. List shortcuts such as
  `Enter` and `Ctrl+A` only target visible songs or the open queue drawer.
  Library search labels the last successful results when the draft changes or
  a request is pending or failed. **Retry** resubmits the failed query without
  overwriting a newer draft. Each library keeps up to eight recent searches;
  clearing them affects only that source. Legacy global history is adopted once
  by the active library (the last configured Navidrome profile if browsing
  Bilibili). Search terms are excluded from exported preferences.
- Bilibili account sign-in by QR code and browsing your own favorite folders,
  usable without a Navidrome server. Folder pages and video parts appear in
  ordered batches, with loading feedback and Retry after a failure. Full-list
  playback waits for every page to finish; individual preview tracks can be
  queued from their actions menu. Play a selected part, all parts of a video,
  or the whole folder, and append tracks to the source's queue.
  Independent AAC-LC audio is selected by accessible declared bandwidth,
  with backup addresses and bounded playback URL refresh. Multi-part tracks
  show their part names, with video/collection context shown separately;
  single-page videos hide redundant part numbering. Credentials,
  queues, history and artwork are isolated by source, and Bilibili audio uses
  bounded temporary caches. A dedicated Bilibili Home shows source-isolated
  recent listening and recently opened folders. Continue Listening is a compact
  card paired with folder shortcuts when space allows; its play control sits
  beside the metadata, while recent-track play controls overlay the thumbnail.
  Narrow content stacks the feature cards rather than stretching their controls.
  The folder browser supports local name filtering and bounded card batches;
  artwork uses 16:9 thumbnails
  in the shared memory-bounded cache, with explicit placeholders when no cover
  is available. Folder covers are read from list metadata when provided, then
  loaded lazily from account-owned folder information with at most four
  requests in flight; stale list/account replies are ignored and refresh can
  retry failures. Bilibili's Search page accepts explicit video queries, BV/AV
  IDs, official video URLs and b23.tv links; results are paged metadata and
  open a part preview before playback. Part selection, play-all and append-all
  reuse the existing audio engine, with source/request checks and independent
  account-free short-link resolution. Requests use the configured source route.
  Bilibili favorite actions save a video to an owned folder or remove it from
  the current folder after confirmation. Operations verify the account, video
  AID, target owner, CSRF and resulting membership; uncertain results require
  a status check and never automatically repeat a POST. Video-level changes
  affect all parts of that video without stopping current playback.
  HE-AAC, FLAC and Dolby playback, video output, and Bilibili folder creation,
  rename/delete or reordering are not supported in this version.
- Album cover art loaded from the Navidrome API
- Native font discovery with a CJK-capable UI family selected per platform:
  Microsoft YaHei/JhengHei UI on Windows, PingFang on macOS, and
  Noto/Source Han/WenQuanYi/Sarasa on Linux when installed. Missing candidates
  safely retain GPUI's system fallback, and compact UI text stays at 12px or
  larger for consistent Chinese rendering.
- Interface languages: English, Simplified Chinese (简体中文) and Traditional
  Chinese (繁體中文), switchable from Settings and applied instantly without a
  restart, or “System” to follow the OS language (Hant/TW/HK/MO regions get
  Traditional, other Chinese locales Simplified, everything else English). Every
  label, empty state, tooltip, dialog, desktop notification and player error is
  translated, with `%{name}` placeholders preserved across languages. The
  default locale is embedded at build time from `locales/*.yml`, missing keys
  fall back to the English source text, and `src/i18n_tests.rs` fails the suite
  if a `t!()` key is missing from any catalog, is no longer used, or changes its
  placeholder set
- Responsive album and artist grids with virtualized-ready component foundations
- In **Settings → Appearance → Song list → Row density**, choose Comfortable
  (64px), Standard (56px, the default) or Compact (48px). This changes row
  height and cover size across song lists, the queue and history. Switching
  density keeps your selection and scroll position, adjusting only as needed
  to keep a visible cursor in view or fit the end of the list.
- Album, artist and playlist headers scale artwork, serif titles and spacing
  to fit the window. On narrow screens actions move below the cover and title.
  Hover over a truncated title to read the full name. Album and playlist
  headers collapse on scroll only when the list will still need to scroll.
- Bright magazine-style interface: warm off-white surfaces with a warm black dark mode, serif headings, a fixed rose brand color for controls and selection, soft cover-colored backgrounds on content, floating player and queue cards, and shelves whose cover count follows the window width
- Audio playback with play/pause, stop, previous/next, seek, and queue
  progression. Controls respond immediately to accepted commands; listening
  history, track notifications, Scrobble thresholds and retry confirmation wait
  for connected output and observed progress. Failed startup buffering creates
  no listening event or track notification.
- The floating player keeps previous, play/pause, next, queue and volume
  directly accessible. Below 960 px of usable width, **More actions** holds
  desktop lyrics and the equalizer. Below 760 px, the seek bar gets its own
  row and shuffle/repeat move into More; below 480 px, the cover is hidden
  and the favorite button also moves into More. Buffering and retry feedback
  replace the track subtitle instead of shortening the seek bar.
- Drag the progress bar to preview a time in the main, fullscreen or mini
  player. Releasing seeks once; changing tracks during a drag cancels that
  seek. Progress updates use elapsed time as well as a percentage threshold so
  long recordings no longer wait tens of seconds between thumb movements.
- Stall detection and recovery: when audio stops arriving (bad Wi-Fi, overloaded
  server, idle-timeout proxy) the player bar and mini player switch to a
  "Buffering Ns" state instead of looking frozen, and playback resumes from the
  interrupted position. Failures are classified as network, server, decode, or
  local output problems so users can tell whose fault it is; network and 5xx
  failures reconnect automatically twice with backoff before reporting an error,
  and a Retry button re-opens the stream at the exact failure point on demand
- Next-track preloading near the end of a fully buffered track. Prepares a
  bounded startup buffer, then sleeps until needed; supports shuffle and repeat,
  cancels stale queue/quality/seek requests, and falls back to ordinary playback.
  Prepared tracks join the current output stream at the sample boundary without
  waiting for UI polling, including across sample-rate and channel changes.
- A queue started from a cross-source playlist has its own `mixed-session.json`.
  Restarting restores the selected track, position, queue order, origins and
  shuffle history without overwriting any source's independent queue. If the
  mixed session is invalid or references a removed source, startup falls back
  to the playback source's own queue. Starting a single-source list switches
  back to that source's session.
- Editable playback queue: play next, append to queue, remove, reorder,
  clear-after-current and clear-all, plus append-all from albums and playlists.
  Use Undo or `Ctrl+Z` in Up Next within eight seconds to reverse a removal,
  clear or reorder. Later additions stay in the queue and switching tracks
  within the same source keeps the new track playing.
- Song radio from any track action menu or the Now Playing screen: the seed starts
  immediately while the shared recommendation engine builds a 24-track
  continuation from server similarity, same-artist and same-genre facts.
  Artist radio uses its own artist context, popular tracks and bounded album
  candidates instead of forwarding the first popular song to song radio. Both
  modes apply the same local listening-history deferral, deterministic ranking,
  ID de-duplication and artist/album diversity rules as Daily Mix, and attach an
  explainable reason plus a persistent SongRadio/ArtistRadio queue origin.
  Servers without Sonic Similarity use the artist/genre fallbacks. In-flight
  results are scoped by generation and server, so a manual queue edit or server
  switch cannot overwrite the user's Up Next. Artist pages continue to show up
  to 12 popular songs and prefer stable artist IDs when the server advertises
  the OpenSubsonic Top Songs extension.
- Opt-in automatic continuation in the Up Next drawer: when ordinary sequential
  playback naturally reaches the queue boundary, the shared recommendation
  engine appends up to 20 queue-related tracks and resumes playback. Repeat-one,
  repeat-all, shuffle and manual Next never trigger generation. Any manual
  insert, append, removal, reorder or clear operation cancels an in-flight task;
  generation and server checks reject late results. Generated queue rows carry
  compact Daily Mix, Song radio, Artist radio or Auto source badges, and the
  preference plus queue origins survive restart.
- Contextual queue drawer toggled from the player or `Q`, with `Up Next` and
  `History` views. History reuses the server-scoped listening events rather than
  guessing from queue indexes, so shuffle order, loops and duplicate tracks are
  preserved; reconnects do not create duplicate events. Up to 200 recent plays
  are shown newest-first and can be replayed by double-click, Enter or the row
  menu. Playing a single history row replays only that event. Closing the
  drawer clears its multi-selection without disturbing a library selection.
  Opening the drawer while Settings covers it reveals the existing tab.
- The sidebar Search button and global `Ctrl+F` both focus the search field
  and record one history entry. `Ctrl+F` instead searches within Settings,
  a server playlist or the Bilibili favorite folder browser when applicable.
  The title bar and `Alt+Left` close one overlay before leaving Now Playing
  or stepping back through browsing history. `Alt+Right` restores a forward
  entry when no overlay is in the way.
- In Settings, press `Ctrl+F` and type a control name or alias in English,
  Simplified Chinese or Traditional Chinese. For example, `ReplayGain`,
  `响度` and `音量標準化` all locate **Playback → Volume normalization**.
  The first match is highlighted without changing the setting. Click another
  result to jump to it, or press `Enter` in the search field to reveal the
  selected result again after scrolling. Clear the field or press `Esc` in it
  to return to the previous section and scroll position. The index contains
  control labels and aliases, not your account names, addresses or file paths.
- Import playlists from NetEase Cloud Music or QQ Music: paste a direct link,
  mobile share link, official short link, or full share message. Public playlist
  metadata is fetched without a third-party login or audio streams, with source
  counts checked to prevent silent truncation. Each track is fuzzy-matched
  against your own library using title, primary artist and duration, then
  reviewed side by side as matched, unmatched or unchecked before a same-named
  Navidrome playlist is created. Matching runs four workers with live progress,
  tolerates isolated request failures and remains cancellable
- Independent shuffle toggle and repeat control (off / all / one) in the
  player's transport controls, persisted across restarts. Shuffle keeps a
  play history so Previous returns actually played tracks and short-term
  repeats are avoided; legacy single-mode configs and sessions migrate to
  the new two-dimensional mode automatically
- Navidrome now-playing and scrobble sync: reports the current track and
  records completed plays (50% or 4-minute threshold), failures never interrupt
  local playback
- Daily Mix on Home: one click builds and plays up to 30 unique tracks from
  favorites, frequent/recent listening, similarity, genres, new releases and
  style-filtered exploration. The deterministic per-server daily snapshot uses
  a small familiar anchor, mostly same-style related tracks, and a bounded
  in-style discovery slice; it limits repeated artists and albums, defers the
  latest 50 locally played tracks and the previous mix, excludes the current
  queue, and supports append or “refresh mix”. Results are cached by local date
  and variant; servers without similarity support still use the other sources.
- Home page with collapsible sections: recently played, frequently played,
  random albums and newest albums, fed by Navidrome's album lists
- Album and artist pages with a sort menu (recently added, name, artist, or
  year for albums; name A–Z/Z–A or album count for artists). Sort orders use
  server-side `getAlbumList2` sorting so incremental paging keeps working, are
  persisted across restarts, and legacy configs safely default to newest-added
  and name order
- Genre browsing: a Genres sidebar entry lists every genre with album and song
  counts (Subsonic `getGenres`), and each genre page shows its albums with the
  same incremental paging as the Albums page (`getAlbumList2 type=byGenre`)
- Search results can be filtered to All, Artists, Albums, or Songs with a
  segmented control. **Show all results** removes a filter with no matches;
  **Edit search** focuses the input when all categories are empty.
- Multi-disc albums list their tracks in (disc, track) order, with missing
  numbers sorted last instead of breaking the order
- Library views distinguish an initial load, an empty response and a failed
  request. Failed refreshes keep the previous collection visible with a
  **Retry** button. A failed album page waits for an explicit retry at the
  same offset. Changing directories never shows the previous folder's tracks
  under a new breadcrumb. Without an active source, open **Music sources**
  directly from the library.
- A listening-first Home surface: the current track (or latest recent album)
  becomes a cover-colored Continue Listening feature, while recent, frequent,
  newest, and random albums are limited to short previews with Random collapsed
  by default
- Responsive desktop compact mode below 1040px: the sidebar becomes an icon rail,
  the player narrows its metadata/control zones, and song tables hide secondary
  columns and actions without removing them from menus. Bilibili uses the same
  rail padding and hides its account heading when collapsed; long account names
  stay on one truncated line when the sidebar is expanded
- Persistent volume with mute/restore, mouse-wheel adjustment, and a compact
  vertical slider shown above the player on hover
- Audio output device management: pick a specific output device (or follow the
  OS default) from Settings, persisted across restarts, with the active
  device's real sample rate and channel count shown for diagnostics.
  Switching devices keeps the current track and position, rebuilding the
  stream on the new output while preserving pause state; a missing target
  device falls back to the system default
- 10-band graphic equalizer (31.25 Hz to 16 kHz, +/-12 dB per band) with
  eight built-in presets, opened from an EQ button in the bottom player bar
  as a popover (click outside to dismiss, drag sliders while listening).
  Filtering runs in the audio worker after ReplayGain gain and before output
  conversion, so loudness measurement stays EQ-independent; changes take
  effect on the playing track within ~20 ms without restarting it
- ReplayGain volume normalization (Off / Track / Album) so loud and quiet
  tracks play at a similar level, with peak-based anti-clipping; falls back to
  locally measured loudness when the server provides no ReplayGain metadata
- Single-click song selection, double-click playback, and highlighted animated
  now-playing rows; frequent actions stay inline while the full action set remains
  available from the row menu
- Dedicated now-playing screen with Navidrome lyrics and synced lyric highlighting
- Word-by-word highlighting from OpenSubsonic songLyrics v2 and NetEase YRC,
  with timed foreground fill and ordinary line highlighting as a fallback.
  It is enabled by default; toggle it in Settings → Lyrics or the lyrics actions
  menu. Enable NetEase as an online source, search and select a word-timed
  candidate when the current lyrics have only line timing. The candidate list
  can show only word-timed results. Saved choices and timing adjustments work offline.
- Optional LRCLIB, Kugou and NetEase Cloud Music lyrics for any music source,
  with source-first, online-first, and manual-only policies. Enable online lyrics
  and select individual sources in Settings → Lyrics; automatic lookup tries
  LRCLIB → Kugou → NetEase, skipping disabled sources. Existing installations
  keep LRCLIB as their only selected source until the new sources are enabled.
  Requests send song metadata through an independent connection setting.
  Automatic matching checks titles, artists, performance versions and duration;
  Bilibili videos with no reliable artist metadata use manual search.
- Search all enabled sources together or select one source; candidates identify
  their source and usable results remain available when another service fails.
  Preview alternative lyrics before applying them, remember a choice
  per source and song, restore automatic selection, or display synced lyrics as
  plain text. Per-song timing adjustments apply to both highlighting and seeking.
  Lyrics timing opens an inline bar with 0.1- and 0.5-second nudges; adjustments
  take effect immediately and are saved for this song. To correct a larger
  mismatch, choose Align to clicked line and click a line as it starts being
  sung. The list holds its layout while alignment is armed; Esc cancels only
  that alignment, and ordinary lyric clicks still seek. Reset restores the
  source timing, and the current shift remains visible when the bar is closed.
  Remembered lyrics work offline, and clearing automatic cache keeps personal
  choices and timing adjustments.
- Create, rename, and delete Navidrome playlists; add songs or whole albums,
  save the current queue as a playlist, and move or remove individual entries.
  Duplicate tracks keep their order; shared playlists owned by others are read-only.
- Mixed local playlists, queues and history show the music source on each row.
  Hover over the badge or open **Song info…** to see the provider and profile.
  Healthy single-source lists omit repeated badges. If a source was removed,
  a sign-in is required or an offline copy is missing, the row explains why
  playback is unavailable. The local playlist keeps the entry: you can still
  select, reorder or remove it. These checks use current configuration and
  in-memory status; network reachability and files on disk are checked at
  playback time, not by probing every row as you scroll.
- Drag a track in Up Next, a local playlist or an editable server playlist.
  The rose line shows the insertion point: drop on the upper half of a row
  to insert before it, or the lower half to insert after it. The line follows
  the list as you scroll. Press `Esc` or release outside to cancel. When
  reordering is unavailable, hover over the info icon above the artwork or
  open the row menu for the reason. To clear sorting, click the sorted column
  until its arrow disappears.
- Local search within playlist details and Bilibili favorite folders: type a
  title, artist or album, or an uploader/video/part/collection name for Bilibili.
  Search runs locally after the entire list has loaded, preserves original
  order and duplicate entries, and shows matching/total track counts. The
  search icon beside the action menu or `Ctrl+F` expands and focuses the input to
  the icon's right in the same toolbar, with the icon staying fixed. Icon,
  editor and close button share one capsule surface matching the full-library
  search style, instead of a separate boxed input beside the icon. Closing
  retracts the capsule and clears the filter. While search is open, the header
  stays expanded so the query and matching count remain visible as you scroll.
  Focus highlights the capsule's inset rounded border.
  Escape clears the query first, then collapses search and focuses the list.
  Double-clicking a result starts at its original
  position in the complete playlist; batch actions use only selected results,
  while Play all/Append all continue to use the whole playlist. Filtered menus
  remove the exact original entry; clear search before reordering. Queries
  stay in memory for the current playlist and reset on playlist/source changes.
- Artist and album names are clickable links everywhere they appear: song
  rows (artist column and album subtitle), the player bar, the now-playing
  header, album cards, and the album detail header all navigate to the
  artist or album page on click, with a hover highlight to signal the link.
  Items without a server-provided artist/album id fall back to static text
- Click a song row to select it or double-click to play. Hovering a playable
  row replaces its number or waveform with a Play button without shifting the
  title. Ctrl/Shift-click on the button still selects; during multi-selection
  checkmarks stay visible instead. The current track has an accent bar and
  title, distinct from the selection background and keyboard outline.
- Song lists support batch selection: Ctrl+click toggles rows, Shift+click
  selects a range from the keyboard cursor, Ctrl+A selects all, Esc clears.
  A floating action bar offers play / play-next / add-to-queue / add-to-
  playlist / favorite (smart direction) for the whole selection, and Enter
  plays it. Queue batch play and Enter jump to the first selected position and
  preserve the complete queue. In Up Next and History the compact selection bar
  keeps the count, Play and Clear visible. Up Next also exposes Remove. Open
  **More actions** for play-next, append, playlist and favorite actions. Mixed
  selections can still be saved to a local playlist.
  Selection follows queue entries through
  insertions and reordering, including duplicate songs; removing selected entries
  keeps the surviving selections and clears a removed cursor
- Shift+Up/Down extends the multi-selection around its anchor (folding back past
  the anchor shrinks it naturally), and “Song info…” in the song menu opens a
  read-only dialog with track, disc, duration, format (suffix, bit rate, file
  size), file path and server id
- Song actions are available from right-click and the “…” button in song lists,
  search results, playlists, and the queue
- Linux MPRIS media session for desktop media controls: track metadata, local cover
  artwork, playback status, position, volume, play/pause, previous/next, and seek.
  Controls work while minimized; a missing session bus does not prevent startup.
- Repeated songs and albums have independent hover controls, including across
  Home sections and within the playback queue
- Rotating vinyl cover art on the lyrics page and mini player;
  pauses at the current angle when playback pauses or the window is hidden,
  and renders at up to 20 fps.
  The current cover is decoded once in a background worker and kept as one
  192×192 source (144 KiB of CPU pixels). Each visible angle samples this source
  directly, keeping text and contours sharp without crossfading displaced frames.
  Display-sized filtering is reused, and resolution is capped on high-DPI displays
  to keep memory bounded. Only current and outgoing textures enter the GPU atlas;
  replaced textures are explicitly released, with one circular edge per cover.
  Switching tracks on this page parks the tonearm, slides the old record out,
  inserts the new one and lowers the arm (about 2 seconds). The outgoing cover
  retains its source and exact frozen angle; quick skips update the destination record.
  The stylus follows playback progress from the outer to the inner groove,
  with smooth seeking and pause/resume motion. Exchanges finish immediately
  when the page is hidden, settings open or the mini player is active.
- Cover loading keeps at most four source downloads/decodes in flight and
  requests 384px artwork. The in-memory source cache targets 32 MiB / 512
  entries while browsing and trims to 8 MiB / 96 entries after 30 seconds
  without artwork activity. Visible, playing and preloaded covers are protected.
  **Settings → Logs → Memory usage** reports already decoded images without
  decoding artwork just to measure it. **Release image memory** remains
  available for manual cleanup. No audio or offline files are deleted.
- Mini-player mode that shrinks the main window into a compact, always-on-top
  capsule (256x58) with a rotating circular cover on the left, song title,
  artist and elapsed time in the center, and inline prev/play/next controls on
  the right. It uses a full-pill surface with transparent corners, a soft
  cover-colored gradient and a thin, draggable seek bar along the bottom edge. The background and border share
  a cached device-pixel texture with supersampled corner coverage. Clicking
  the cover returns to the lyrics page; dragging the background moves the window.
  Scrolling the wheel adjusts volume and briefly shows it in the time label
  and progress line. Long metadata and buffering/error feedback remain readable.
- Fullscreen “Vinyl Salon” presentation for large displays: charcoal and
  champagne colors, a rotating record and tonearm on the left, large synced
  lyrics on the right, and shared playback, seek, shuffle/repeat and volume
  controls below. Use the titlebar button or `F11` to enter and `Esc` to return
  to the previous page; entering from mini first restores the normal window.
  Controls fade after 3.2 seconds of idle playback. `H` hides/shows controls,
  `T` toggles translations and `V` toggles the real output waveform envelope.
  Lyric timing adjustments and word highlighting carry across player modes.
- Server settings persisted locally as JSON
- Language preference persisted locally (`System` by default); the Windows tray
  menu keeps the language it was built with until the next launch, while the
  Linux tray menu refreshes with the next playback-state update
- Navidrome-synced favorites for artists, albums, and songs
- Track-change desktop notifications on Linux (D-Bus) with the cached cover,
  title, artist and album; notifications send in the background, and rapid
  switching keeps the latest pending track and replaces the previous notification
  instead of stacking, and failures are silently ignored
- Linux system tray (StatusNotifierItem via ksni): left click toggles
  playback, the menu offers play/pause, previous, next, show window and exit,
  with both the play/pause label and the icon (eighth note / pause bars on a
  dusk-gradient badge) synced to the player state; Windows keeps its
  tray-icon implementation
- Optional "close button minimizes" setting (off by default): the window X
  button and platform close minimize instead of quitting, while tray Exit
  still quits; some Wayland compositors ignore minimize requests
- Light theme by default, with light, dark, and system-following appearance
  options; the light theme's secondary text (hints, subtitles, metadata) is
  darkened from neutral-500 to neutral-600 so small text stays readable on
  tinted cards, while the dark theme keeps the stock palette
- Borderless client-drawn window with native minimize, maximize, resize, and close behavior
- Desktop support: Windows and Linux are the verified platforms, including
  tray, media-session, credential-store and window integrations. macOS builds
  and uses the shared GPUI UI, but its native integrations are not implemented
  yet and macOS is currently untested (no macOS device available). See
  [`docs/PLATFORM_SUPPORT.md`](docs/PLATFORM_SUPPORT.md) for the capability
  matrix and known limitations.

## Build and Run

Use a recent stable Rust toolchain (verified with Rust 1.100.1; GPUI 0.3 requires
a toolchain with `trim_prefix_suffix`). The UI depends on `gpui-kit` 1.1.0 with the
GPUI Fast 0.1.24 backend, which supplies the GPUI core, platform, component and
icon crates. `Cargo.lock` pins the complete dependency set.

```bash
cargo run --locked
```

For a release build:

```bash
cargo build --release --locked
```

## Prebuilt packages

Pushing a `v*` tag runs the `Release` workflow and publishes GitHub Release
packages for Windows x86_64 (zip) and Linux x86_64 (tar.gz). The workflow can
also be run manually from the Actions tab; manual runs upload artifacts without
creating a release. Linux packages include the binary, a `.desktop` entry, an
application icon and an `install.sh` helper. On Debian/Ubuntu the binary needs
the usual desktop runtime libraries:

```bash
sudo apt-get install libasound2 libfontconfig1 libfreetype6 \
  libxkbcommon0 libxkbcommon-x11-0 libxcb1
```

See [`docs/PLATFORM_SUPPORT.md`](docs/PLATFORM_SUPPORT.md) for platform status.

The first launch opens Music Sources settings automatically. Choose **Set up**
on the server row, enter the Navidrome server URL, username, and password, then
click **Save and connect**.

All providers share **Settings → Music sources**. Choose **Add music source**
and select **Navidrome / OpenSubsonic** or **Bilibili favorites**. Adding a
source opens a dialog; nothing is saved until the server is saved or the
Bilibili sign-in succeeds, and the new source then becomes the current one.
Each row shows a status dot and one action (**Use**, **Set up**, **Sign in** or
**Retry**); its **⋯** menu edits the connection details, signs in again,
chooses the network connection, or removes the source after confirmation.
For Bilibili, scan the QR code with the Bilibili App and confirm; a new account
can choose its network connection in the same dialog. Open a favorites folder
to browse tracks as they load. Once loading completes, use **Play all**,
double-click a part, or use the row menu to play all parts of that video.
During loading, **Play next** and **Add to queue** in the row menu work on
individual tracks. A failed load keeps its preview and offers **Retry**;
the retry replaces that preview as new results arrive. A Navidrome server is
optional. Bilibili sessions use
Linux Secret Service with DH encryption or Windows Credential Manager, with no
plaintext fallback. A locked or unavailable credential store must be made
available before signing in.

Each source uses one of three connections, chosen in its **⋯ → Connection**
menu: **System proxy** (the platform/environment proxy such as `HTTPS_PROXY`,
the default for new sources), **Direct connection**, or a proxy saved in
**Settings → Proxies**. Proxies may be HTTP, HTTPS or SOCKS5 (`socks5://`, or
`socks5h://` to resolve host names through the proxy); a bare
`127.0.0.1:7890` means HTTP. Proxies that need a username and password are not
supported. **Test** checks that a proxy relays a request and shows its latency.
The choice applies to API requests, covers, and audio. Editing a shared proxy
updates all sources that use it, and a proxy can be removed once no source uses
it. Upgrading keeps every source on its previous route: Navidrome servers use
the system proxy, Bilibili accounts stay direct or keep their proxy, identical
legacy addresses share one proxy and distinct addresses remain separate.

For remote sign-in, close the player and run:

```bash
cargo run --locked -- --bilibili-login-web --port 8765
```

This mode binds to `0.0.0.0` and prints a temporary browser path. Replace
`服务器IP` in the printed URL with the remote host address, then scan with
the Bilibili App and confirm. Add `--proxy http://HOST:PORT` (or a SOCKS5
address) when required; the proxy applies only to this Bilibili account. The server expires after
15 minutes. Restart the player after successful sign-in.

To check a saved account from SSH without opening a window:

```bash
cargo run --locked -- --bilibili-check --decode
```

This verifies credential recovery, all pages and parts of the first nonempty
folder, independent audio accessibility, PCM decoding and forward/backward
seeks. Add `--play-seconds 3` to play three seconds on the host at 5% volume;
the output check verifies device connection and playback progress. It cannot
confirm what a remote user hears. Use `--account-index 1` to select an account
when several are saved. No video media is requested.

Config is stored in the platform config directory, e.g.:

- Windows: `%APPDATA%\rs\navidrome\navidrome-client\config.json`
- macOS: `~/Library/Application Support/rs/navidrome/navidrome-client/config.json`
- Linux: `~/.config/navidrome-client/config.json`

Configuration, playback sessions, measured loudness, genre caches, and local
listening history are written through same-directory temporary files and
atomically replaced, so an interrupted save cannot leave a truncated JSON
document. Listening history is isolated per server, bounded to the latest 1000
attempts, and measures actual playback progress without counting seek jumps.

OpenSubsonic audio is cached separately in the configured audio cache directory.
When you choose a folder in Settings, the app creates a managed
`navidrome-client-cache` subfolder. Files written directly into a previously
configured folder by an older version are left in place and aren't reused.
The default cache location is unchanged. Completed tracks are reused without
another download; partial original tracks resume through HTTP Range when
supported. Audio cleanup evicts only recognized cache files when their total
exceeds 4 GiB. Album cover art is stored in `covers/` inside the managed cache,
with a separate 256 MiB limit. Unrelated files, subdirectories, and symbolic
links aren't counted or removed by either cleanup.
Bilibili uses a private temporary audio cache capped at 32 MiB per reader;
larger audio continues through HTTP Range requests, and the temporary file
is released with its reader, so replaying a track downloads its audio again.
Signed playback addresses are resolved again
after restart and are never stored in the saved queue.
Address lifetimes are calibrated to the playurl response's server date and
tracked with a monotonic clock; missing dates leave validation to the CDN.
Expired addresses are checked before a new HTTP range request; cached or
already-decoded audio remains usable. Known expiry triggers an immediate,
quiet refresh that preserves pause intent and the latest seek position.
Network reconnects and signed-URL refresh
have separate retry budgets, including API resolution failures during recovery.
CDN probes and streaming follow only same-origin redirects and reuse bounded
connection pools without storing account Cookies in those clients. Resolution
has a 25-second request budget and up to nine audio probes; rate limiting stops
further requests. Loaded favorite parts reuse their validated identity and take
duration from playurl, avoiding an extra video-info request. If a user-selected
track fails to resolve, the previous track keeps playing if it has not ended;
an already-ended track stays stopped instead of advancing its old queue.

Diagnostic logs are written to the platform local data directory under
`logs/navidrome-client.log`. The file rotates to `navidrome-client.log.old` at
5 MiB. Stream URLs are logged without authentication query parameters.
Open **Settings → Logs** to view recent entries, search by keyword, filter
warnings/errors or playback events, and copy a report with the current playback
snapshot. The viewer refreshes every two seconds while visible; turn off auto
refresh to select text. **Write logs to file** defaults on, is saved locally and
takes effect immediately. Turning it off keeps recent logs available in memory
without adding to the file. **Open log directory** opens the folder in the file
manager. File rotation also runs during playback once the file reaches 5 MiB.
Audio output stream errors and persistent playback stalls are also recorded,
including output format, position, buffering and worker state, to help diagnose
sleep/wake and device changes. Logging does not automatically repair the output.

## Translations

UI copy lives in `locales/`, one flat `"key": "text"` line per string, where the
key is the English source text used by `t!("…")` in the code and the value is
what that language shows. The catalogs are embedded at build time:

- `locales/en.yml` - source catalog (value equals key)
- `locales/zh-CN.yml` - 简体中文
- `locales/zh-TW.yml` - 繁體中文

To add or change a string:

1. Use it in the code as `t!("Full English sentence")`; keep interpolation as
   `%{name}` (rust-i18n's syntax - `{name}` is **not** replaced and would be
   shown literally).
2. Add the same key to all three catalogs, keeping every `%{name}` placeholder
   exactly once.
3. Run `cargo test i18n`. The guard tests fail when a `t!()` key is missing from
   a catalog, when a catalog still carries a key the code no longer uses, when a
   translation drops or renames a placeholder, or when the runtime switch
   between the three languages stops working.

Do not translate server-provided metadata (titles, artists, album and playlist
names), log messages, or MPRIS protocol values such as `Playing`/`Paused`.

## Product and Development Roadmaps

Product positioning, capability boundaries, information architecture, and the
ordered discovery roadmap are defined in [`PRODUCT_PLAN.md`](PRODUCT_PLAN.md).
The checkbox-based engineering backlog and completion record remain in
[`DEVELOPMENT_PLAN.md`](DEVELOPMENT_PLAN.md). See the [interaction and reliability
tracker](docs/plans/optimization-tracker.md) for individual OPT tasks, acceptance
criteria, and verification results. Update the development plan with the
completion commit whenever a milestone is finished; product scope changes must
be reflected in the former before implementation starts.

## Architecture

UI code imports GPUI through `gpui_kit` and styled components through
`gpui_kit::component`. Kit initializes the platform and window root; the
application asset source combines custom player icons with Kit's built-in icons.
Application icon loading and enumeration use one embedded-file registry, keeping
custom asset precedence and the existing icon paths.

The default cover uses abstract blue-violet and peach ribbons. Its editable
source is `assets/default-cover.svg`; the client embeds the generated 1024px
`assets/default-cover.png`. To regenerate it, run `python assets/gen_default_cover.py`
with Pillow and a local Chrome, Chromium, or Edge installation. The generator
renders at twice the output size and downsamples with Lanczos filtering.
It also generates 64–512px mip levels. The client uses these to cache thumbnails
filtered at the display's device-pixel size, keeping curves smooth when the
default artwork is reduced on Home, in the library, or in player fallbacks.
Run `python assets/gen_default_cover.py --mips-only` to regenerate the smaller
levels from the existing master PNG without a browser.

Downloaded static covers also receive Lanczos filtering at their display's
device-pixel size. This keeps text and fine patterns smooth when large Bilibili
artwork is reduced into library cards or player thumbnails. Filtering runs in
the background, preserves the center crop, and retains original source bytes
for larger views. Filtered textures are reused by image and size with a 16 MiB
budget. Native full-size textures for detail headers and GIFs have a separate
12-image / 16 MiB budget that counts all animation frames. These are soft
cache budgets, not process limits: the active scene can exceed them to avoid
repeatedly decoding visible images. Inactive textures are released on idle.

To measure the cover cache in an isolated GPUI test process (no server or audio
hardware), run `cargo test -j 5 cover_residency_probe -- --ignored --nocapture --test-threads=1`.
The probe loads 512 distinct 512px PNG fixtures, samples the cache counters,
then simulates the idle timeout. Its RSS is not the full desktop player's RSS.

Audio implementation modules import dependencies explicitly from their owning
modules rather than relying on parent wildcard imports. Decoder buffer sizes,
startup/stall timing, HTTP retry counts and disk-cache capacity live with their
implementations; the facade does not re-export internal stream types for them.

Shared decode-completion flags and cache-byte counters keep their atomic fields
private. Consumers use narrow query methods; publication retains the existing
acquire/release ordering for completion and relaxed ordering for byte progress.

- `src/api.rs` and `src/api/` - Subsonic client facade, authentication, and API modules
- `src/api/lyrics.rs` and `src/api/lyrics/response.rs` - capability-aware lyrics requests and legacy fallback, separate from pure variant selection, timestamp offsets and translation pairing; HTTP contract tests preserve request order and empty-result/error handling
- `src/audio.rs` - public audio handle, shared playback state and worker startup; no HTTP, file-cache or decoder implementation imports
- `src/audio/worker.rs` - worker startup, loop-owned playback resources and ordered playback phases
- `src/audio/worker/commands.rs` and `src/audio/worker/playback.rs` - command dispatch and seek coalescing, prepared-stream attachment, preloading eligibility and playback publication; shared worker ownership retains cancellation and device teardown order
- `src/audio/transport.rs` - pending playback intent, shared command ordering, worker acknowledgements and actual output progress for listening/reporting
- `src/audio/device_output.rs` - owned device stream, player and format; successful replacement before releasing old output, with stable EQ and gapless handles
- `src/audio/output_track.rs` - prepared-stream diagnostics and per-track loudness/gain/EQ/output-format assembly, with private source ownership and explicit sample consumption
- `src/audio/eq.rs` and `src/audio/eq/shared.rs` - native-rate per-channel filtering and opaque shared settings/revision publication; readers copy changed settings before updating coefficients, and cloned handles survive output replacement
- `src/audio/loudness_meter.rs` - cumulative raw-sample RMS/peak accounting and transparent source wrapping, separate from device discovery and output effects
- `src/audio/visualizer.rs` - optional atomic waveform envelopes from consumed player output samples, with transparent sample/metadata/seek forwarding and no audio-callback allocations or locks
- `src/audio/decoder.rs` - decoder construction, bounded PCM production and terminal-result classification
- `src/audio/buffered_stream.rs` - startup-buffer ownership, nonblocking playback consumption and stall timing
- `src/audio/stream_control.rs` - shared cancellation, decoder sleeping/promotion and lifecycle guards, preparation reuse waits, monotonic arrival timing, synthetic silence and first I/O failure retention
- `src/audio/preparation.rs` and `src/audio/preparation_state.rs` - foreground preparation ownership, cancellation on replacement/stop/shutdown, completion identity, wait timing, pause intent and thread creation failures
- `src/audio/track_state.rs` - current stream source, decode diagnostics, gapless clock boundaries and shared playback snapshots
- `src/audio/track_transition.rs` - reserved-track start/cancel arbitration, immutable boundary/loudness metadata and once-only event consumption, separate from sample-chain ownership
- `src/audio/stream_cache.rs` - disk-cache ownership, contiguous byte progress, partial-file reuse, speculative isolation and verified publication
- `src/audio/http_stream.rs` - HTTP byte cursors, cache reuse, range reads and retries
- `src/audio/stream_response.rs` - validated audio responses, range bounds, source length checks and bounded server-error diagnostics
- `src/audio/next_track.rs` - deferred reservations, prepared-stream reuse, armed handoff ownership and worker shutdown cleanup
- `src/audio/preload.rs` - next-track job scheduling, stale-result rejection and prepared-stream reuse, separate from shared stream control
- `src/audio/gapless.rs` - continuous output and sample-accurate prepared-track handoff, using the separate transition state machine
- `src/playback_timeline.rs` - shared song duration selection and bounded, saturating relative seeks for UI and system media controls
- `src/app.rs` and `src/app/` - GPUI orchestration, views, and isolated feature state
- `src/app/style.rs` and `src/app/style/` - design tokens, kit theme overrides, serif headings, raised surfaces, button recipes, the shared cover column grid, normalized cover tints and genre color blocks; page code reads its colors and visual sizes from here
- `src/app/shell/layout.rs` - sidebar, drawer, padding and content width computed from the current frame's window size
- `src/app/widgets/shelf.rs` and `src/app/widgets/detail_hero.rs` - Home shelves on the shared grid, and the header shared by album, artist and playlist pages
- `src/app/shell/titlebar.rs`, `src/app/shell/sidebar.rs`, `src/app/shell/navigation.rs` and `src/app/shell/view_state.rs` - window navigation, shared section presentation, isolated navigation/overlay transitions and detail-page relationships
- `src/app/home/view.rs`, `src/app/home/feature_view.rs`, `src/app/home/section_view.rs` and `src/app/recommendations/daily_mix_view.rs` - Home composition, listening feature, lazy album sections and Daily Mix controls
- `src/app/player/controls.rs` and `src/app/widgets/favorite_button.rs` - shared player styles, shuffle/repeat controls and favorite buttons
- `src/app/player/bar.rs` - responsive player bar layout, current-track artwork, metadata, navigation and accessory controls
- `src/app/player/progress.rs` - playback progress, buffering feedback and playback retry
- `src/app/player/fullscreen/` - Vinyl Salon layout, lyrics and controls, native fullscreen intent/restore state, idle fading and real waveform painting, sharing the existing playback engine
- `src/app/sound/volume_view.rs` and `src/app/sound/volume.rs` - volume panel rendering and shared wheel-volume dispatch for the player bar and mini player
- `src/app/widgets/page_controls.rs`, `src/app/widgets/page_state.rs`, `src/app/widgets/empty_state.rs` and `src/app/widgets/skeleton.rs` - page controls, loading placeholders, empty panels, offline guidance and retry banners
- `src/app/library/browse_view.rs` - library browse pages, local sort menus and genre grids
- `src/app/library/album_grid.rs` and `src/app/library/artist_grid.rs` - reusable library artwork cards
- `src/app/widgets/metadata_links.rs` and `src/app/library/navigation.rs` - artist and album links sharing small navigation projections with song menus
- `src/app/sound/equalizer_view.rs` - player equalizer popover, presets and band controls
- `src/app/widgets/scrolling_text.rs` and `src/app/widgets/scrolling_text_state.rs` - scrolling labels, bounded font-aware measurement cache and animation timing
- `src/app/shell/overlays.rs` - shared queue and settings transitions, device refresh on open and focus restoration on close
- `src/app/settings/search.rs` - multilingual settings index, per-control highlights and one-shot scrolling to measured rows
- `src/app/settings/view.rs`, `src/app/settings/overlay.rs` and `src/app/settings/navigation_view.rs` - settings composition, overlay and shared section presentation
- `src/app/settings/playback_view.rs`, `src/app/settings/desktop_view.rs` and `src/app/settings/appearance_view.rs` - section-specific preference controls
- `src/app/shortcuts/dispatch.rs`, `src/app/shortcuts/edit.rs` and `src/app/shortcuts/config.rs` - key dispatch, recording/conflict workflows and shortcut-only save-failure rollback
- `src/global_shortcuts.rs` and `src/global_shortcuts/` - shared binding validation and parsed registration keys, owned registration replacement and cleanup, and a separate Windows API/message-loop adapter
- `src/app/shortcuts/repeat.rs` - matched-key repeat suppression with a shared 250ms clock, preserving selection-movement exemptions across library resets
- `src/app/shortcuts/settings_view.rs` and `src/app/shortcuts/row_view.rs` - shortcut section composition and shared app/global binding rows, preserving platform restrictions and feedback
- `src/app/settings/sources_view.rs`, `src/app/settings/source_row.rs`, `src/app/settings/proxy.rs`, `src/app/settings/dialogs.rs` and `src/app/server/form_view.rs` - music source list and row states, shared proxies and their tests, settings dialogs, and the server dialog
- `src/models/network.rs` and `src/source/route_probe.rs` - per-source routes (system, direct, proxy), proxy normalization and migration, and the proxy reachability test
- `src/app/server/profiles.rs`, `src/app/server/lifecycle.rs` and `src/app/server/cache.rs` - profile changes, outgoing-server persistence, reconnect resets and restoration of server-scoped caches
- `src/app/server/profile_edit.rs`, `src/app/server/remove_dialog.rs` and `src/app/server/removal_state.rs` - server form workflows, removal dialog rendering and events, and single-use removal targets independent of reconnecting library state
- `src/app/queue/edits.rs` - owned queue additions, selected-index corrections, shuffle-history remapping and removal outcomes
- `src/app/queue/navigation.rs` - borrowed queue progression, controllable shuffle choices and prepared forward/backward history shared with preload targeting
- `src/app/playback/modes.rs` - shared shuffle/repeat edits and mode-only persistence, retaining requested runtime modes on save failure and avoiding unchanged radio saves
- `src/app/songs/reorder.rs` - drag eligibility, live insertion preview and validated queue and playlist moves
- `src/app/songs/selection.rs` - scoped cursor, multi-selection, fixed range anchors and bounded remapping after list changes
- `src/app/songs/scope.rs` - nine typed list scopes shared by rendering, selection, scrolling, playback and menus, with stable IDs, page/drawer routing and layout rules
- `src/app/songs/playback.rs` - shared row, detail-page and multi-selection queue actions, validated playback plans and existing queue targeting; full-list appends retain scope origins while selected appends remain manual
- `src/app/songs/source_badge.rs` and `src/app/playback/availability.rs` - per-track source identification and known playback blockers for mixed lists
- `src/app/songs/density.rs` - shared row and artwork sizes, cover prefetch ranges and scroll anchoring across density changes
- `src/app/songs/view.rs` and `src/app/songs/row_view.rs` - virtualized list layout with its multi-selection toolbar, and individual song rows with their playing/hover indicators
- `src/app/songs/row_actions.rs` - shared row event dispatch with queue occurrence resolution for delayed clicks, moves, removals and menu opening
- `src/playlist/loading.rs`, `src/source/bilibili/library.rs` and `src/source/bilibili/library/batches.rs` - bounded playlist updates, page-by-page favorites traversal and an ordered four-video window; the first batch is immediate, later batches contain at most 128 tracks and use a 100 ms flush timer while waiting for video details
- `src/app/playlists/library/loading.rs` and `src/app/playlists/loading.rs` - cancellable preview ownership, request/source checks, explicit completion and bounded UI polling; retry replaces the old prefix and authorization failure clears it
- `src/app/playlists/detail_view.rs` - loading placeholders, preview counts, stable status-row height and Retry feedback; full-list queue actions require successful completion and delayed playlist rows/menus validate their snapshot
- `src/app/songs/info_view.rs` - read-only track metadata dialog
- `src/app/playback/occurrence.rs` - playback identity, terminal handling and reporting once per occurrence
- `src/app/playback/start.rs` - prepared stream requests and accepted queue, selection, shuffle-history and resume-position updates
- `src/app/playback/preload_state.rs` and `src/app/playback/preload.rs` - accepted next-track reservations, occurrence/quality reuse checks and one-time gapless event application
- `src/app/playback/session_state.rs` - prepared session restoration, server identity checks, bounded resume/display/save timelines and save throttling
- `src/config/server_writer.rs` - serial background server-cache writes, one pending snapshot per server and data kind, retry ownership, flushes and cancellation before cache deletion
- `src/config/server_writer/mailbox.rs` - private synchronization, retry deadlines and fresh-attempt receipts; immutable write tasks carry their own revision through completion, preserving newer pending snapshots
- `src/app/shell/polling.rs` and `src/app/shell/redraw.rs` - background polling, playback redraw cadence, visibility recovery and shared cover animation eligibility
- `src/typography.rs` - installed-font discovery and platform/locale-aware UI font selection
- `src/vinyl.rs` and `src/vinyl/frames.rs` - current-cover texture ownership, cancellable background decoding and bounded single-angle rasterization
- `src/vinyl/rotation.rs` - texture-independent continuous rotation timing, advancing only when artwork is ready
- `src/vinyl/composite.rs` - display-sized source filtering, exact-angle sampling and bounded GPU texture ownership
- `src/vinyl/motion.rs` and `src/app/covers/turntable.rs` - record-exchange timing, progress-driven tonearm motion and outgoing cover retention
- `src/media_session.rs` and `src/media_session/` - shared media commands and snapshots, Linux MPRIS and Windows SMTC integration
- `src/media_session/linux/interfaces.rs` and `src/media_session/linux/artwork.rs` - MPRIS interface contracts and connection-owned local artwork, with separate file preparation, publication, replacement and directory cleanup
- `src/tray.rs` and `src/tray/` - shared commands and platform routing, backend-owned Linux SNI handles and Windows message loops, centralized Linux menu callbacks and isolated ARGB conversion
- `src/app/playback/transport.rs` - shared playback controls for UI, shortcuts, tray and media commands, plus manual stream retry
- `src/app/desktop/media_commands.rs` and `src/app/desktop/media_command_state.rs` - media command dispatch, queue capabilities, playback and seek decisions from the audio handle's current state
- `src/playlist.rs` - playlist edit validation and ordered song occurrences
- `src/app/playlists/edits.rs` and `src/app/playlists/edit_state.rs` - serial playlist writes with request identity and initiating workflow
- `src/app/playlists/dialog.rs` and `src/app/playlists/dialog_view.rs` - playlist dialog inputs, focus, rendering and actions
- `src/app/songs/menu.rs` - song menus with library snapshots and queue occurrence identity
- `src/import/matcher.rs` and `src/import/scoring.rs` - bounded library searches, retry and ordered matching orchestration, separate from pure metadata normalization, scoring and automatic acceptance
- `src/import/http.rs` - shared metadata request sending, HTTP status checks and JSON errors; each source retains its request format and API status rules
- `src/import/netease.rs`, `src/import/netease/hydration.rs` and `src/import/netease/response.rs` - ordered 500-track detail batches and one missing-track retry pass, separate from metadata decoding and complete-playlist validation
- `src/import/qq.rs` and `src/import/qq/response.rs` - public musicu POST requests separated from layered API checks, metadata decoding and unavailable-track accounting
- `src/recommendation.rs` and `src/recommendation/` - shared recommendation contracts, listening affinity, deterministic candidate ranking and multi-pass selection; selection owns uniqueness, diversity and Daily Mix bucket counts together
- `src/recommendation/daily.rs` and `src/recommendation/daily/` - Daily Mix orchestration, versioned cache snapshots, style admission and bounded fact collection with ID-only album request plans; shared metadata and genre-seed helpers keep affinity, style and provider requests consistent
- `src/recommendation/radio.rs` and `src/recommendation/radio/collection.rs` - song and artist radio orchestration and provider collection, preserving source phases and completion ordering; finalization handles source failures and caps the pool at 180 before shared ranking selects up to 24 tracks
- `src/test_support/http.rs` - test-only HTTP request capture with scripted responses and endpoint handlers shared by metadata import, Daily Mix, radio, lyrics and playlist editing tests; one transport owns header limits, read/write timeouts and worker cleanup
- `src/api/playlists/tests.rs` - playlist state simulation and HTTP contract tests using the shared transport, retaining ordered form parameters and large-playlist coverage
- `src/models.rs` and `src/models/` - shared API and playback data structures
- `src/config.rs` and `src/config/` - configuration persistence, server-scoped caches and migrations
- `src/secrets.rs`, `src/secrets/migration.rs` and `src/secrets/windows_credentials.rs` - credential facade, ordered config migration and Windows API adapter; isolated migration tests cover partial success, failure retention, retries and active-profile mirrors
- `src/msg.rs` - background task results delivered to the UI

Playback uses a read-through disk cache and a buffered HTTP reader. Servers
with byte-range support can start large files without a full download, resume
partial cache files, and seek by requesting only the required part of the
track. Settings provides Original, 128, 192, 256, and 320 kbps quality levels;
transcoded levels request an MP3 stream from Navidrome, and each quality profile
has an isolated cache. The decoded audio queue absorbs longer network
interruptions, while completed
tracks play directly from local storage. MP3, FLAC, AAC, Vorbis, and other
formats supported by `rodio` remain available. Ogg Opus sources cannot be
decoded locally (Symphonia has no released Opus decoder yet), so on the
Original quality level they automatically fall back to a 320 kbps server
transcode — the quality pill and the stream log show the effective level, and
a decode error explains the cause if the server refuses to transcode.

Transport controls share the latest requested position and playback intent while
the audio worker processes commands. Consecutive relative seeks accumulate,
and a seek immediately after selecting a track uses that track's position and
duration. Worker acknowledgements restore the live playback clock; stale results
cannot overwrite a newer request.
Buttons, shortcuts, tray actions and system media controls share the same
play/pause decisions. Each command reads the audio handle's latest accepted
state, so failed preparation or delivery cannot suppress a later retry or make
the next toggle use a pause state that was never accepted.

Manual queue edits update entries, the selected index and both shuffle-history
branches together. Single and batch play-next operations share the same ordered
insertion path. Play-next and append consume prepared song collections across
the application and queue storage, avoiding a second metadata copy; browsed
collections and retained menu snapshots are copied only at the action boundary.
Adding play-next tracks to an empty queue selects its first entry
and enables Play while waiting for an explicit playback request. Stop immediately
finishes the partial listening event, clears playback and pending lyrics/radio
state, and cancels pending track notifications; queued songs remain available.

Queue navigation prepares next/previous targets and optional history updates
without changing application state. Preload targeting shares the same selection
policy, including forward-history and reservation priority, the eight-entry
shuffle exclusion window, and natural versus manual repeat-one behavior.
Prepared history is committed through the existing accepted-audio start path.

Shuffle, repeat and radio-start mode edits share one persistence boundary.
Failed saves keep the requested modes in memory and in later session snapshots;
starting radio changes modes only when disabling repeat-one, preserving shuffle.

Queue edits also remap the list cursor, selected entries and range anchor.
Appending radio or continuation tracks keeps selection on existing entries.
Accepted queue replacements, restored sessions and changed library/history lists
clear selection in the affected scope; failed starts and stale or failed search
results preserve it. Toolbar counts and favorite summaries borrow selected songs;
playlist and favorite batch actions copy only their required IDs or keys. Delayed
queue row events follow the original occurrence through moves and insertions,
and become inert when that occurrence is removed or the queue is restored.

Playback requests prepare the signed URL, effective quality, cache identity and
starting position before changing the queue or current selection. Queue
replacement, shuffle navigation, radio starts and automatic continuation commit
only when the audio worker accepts the command. Rejected requests preserve the
selected track, shuffle history and restored position; deleting the current
entry stops playback if its replacement cannot start. Preloading uses the same
stream-profile preparation as foreground playback.

Session loading and legacy migration share the same server-address comparison,
including omitted HTTP schemes, trailing slashes, host case and default ports;
reverse-proxy paths retain their case. Restoration prepares queue entries,
selection, shuffle history and the resume position together. Saved positions,
displayed progress, seeking and startup requests share the current track's bounds,
while unknown track lengths keep their saved offset.
Play resumes a saved offset or starts from zero; Retry uses the current logical
position, so a finished track's old output position cannot restart it at the end.

Session, loudness, genre, listening-history and Daily Mix files share one
background writer so ordinary updates and periodic saves avoid serialization and
filesystem waits on the UI thread. Each server keeps its latest pending snapshot
for each data kind; failed writes retry after five seconds, including empty
collections, while other kinds can still be saved. Server switches and exit wait
for submitted saves. A switch back can use the latest unsaved snapshots, and
deleting a server's local data cancels all its pending retries and waits for any
active replacement before removing the files. Existing JSON formats and filenames
are preserved; startup reads, legacy migration and global preferences retain
their existing persistence paths.

Each queue entry has a runtime identity that survives moves and removals.
Replaying an entry creates a new playback occurrence; retrying its stream retains
that occurrence's reporting, listening history and media-session identity.
Repeated copies of the same song therefore have distinct media track paths, so
an old absolute-position command cannot seek the next occurrence. Runtime
identities are recreated on restoration; the saved session format is unchanged.

Playlist writes retain whether they came from a song menu, a playlist dialog or
the import review. Accepted results update only that workflow; failed imports
keep their matched tracks in order for retry, and stale or duplicate responses
cannot close a later dialog. Queue menu actions follow the selected occurrence
through moves and insertions. Removing or replacing that occurrence invalidates
the old Play/Remove action, even when the new queue contains the same song IDs.

Scrolling labels cache widths by text, font size and the full font configuration,
including family, weight, style, features and fallbacks. The cache retains at most
20,000 measurements and evicts the least recently used entry when full. Changing
fonts therefore measures the new layout without a bulk cache reset. Navigation
links carry only artist or album metadata, share ID validation with song menus,
and render as static text when the target ID is absent or blank. Song-to-album
navigation preserves the artist ID for the album detail header.

Settings headers and navigation share section titles and ordering. Preference
sections render independently, resolving the audio cache directory only in
Playback. Server form rendering, saving and cancelling share the same target
selection; an obsolete edit target cannot fall back to another server. An
unconfigured active server opens its form automatically, while configured
servers open their forms through the row's edit button.

Sidebar entries and page headings share section titles and icons. Expanded and
collapsed sidebar entries use the same navigation action and library-loading
rules; detail pages keep their library section selected. Back and Escape on a
detail page return to its recorded caller and restore the scroll offset, falling
back to the parent section when there is no history. Home album sections build their grids
only when expanded, preserving the six-album preview limit and the default
collapsed Random section. Navigation state is tested without a window: Escape
clears multi-selection before closing settings, then the queue drawer, then
returning from Now Playing or a detail page. Escape does not traverse history
on top-level pages. Repeated Now Playing entry keeps
the original return page; entry and exit reset lyric following without
discarding cached lyrics or pending requests.

Preloading starts within the last 15 seconds only after the current track's
remaining audio has been decoded, keeping its playback independent of network
bandwidth. One speculative task prepares up to 16 chunks of 4096 frames
(about 1.37 seconds / 512 KiB of stereo PCM at 48 kHz), with the existing 1 MiB
HTTP read-ahead buffer. The decoder then waits on a condition variable. Queue
edits, seeks, playback-mode changes, quality changes and cache-directory changes
invalidate the preparation. A reserved shuffle choice is reused when advancing.
Frontend reservations are recorded after the audio worker accepts the command.
Reusing a preparation requires the same queue occurrence, audio quality and a
zero start position. A stale transition cannot consume a newer reservation, and
queue identity checks prevent another copy of the same song from being promoted.
Each track is normalized to the output device format with its own ReplayGain
and loudness meter. At a natural end, the output callback starts the prepared
track in the same sample request; the UI consumes a single transition event to
update the queue, lyrics, scrobbling and media metadata without restarting audio.
Cancelling and starting a prepared track share one decision, so queue edits also
work at the boundary. Codec delay/padding is trimmed when supported by the
decoder and file metadata; silence recorded in the file is preserved. If the
next track is not ready, playback uses the ordinary switching path.
Unfinished speculative cache files are discarded; validated complete files join
the ordinary audio cache. A cancelled in-flight read can take up to the I/O
timeout to return, while foreground playback can proceed independently.
