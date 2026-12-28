//! Windows Global System Media Transport Controls (GSMTC) integration.

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

use crate::native::{decode_image_bgra, IconBitmap};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub has_session: bool,
    /// Current playback position relative to track start, in milliseconds.
    pub position_ms: u64,
    /// Total track duration in milliseconds (0 if unknown / live stream).
    pub duration_ms: u64,
    /// Raw GSMTC `StartTime` in 100-nanosecond ticks (needed for accurate seek).
    pub start_ticks: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
}

fn now_utc_100ns() -> i64 {
    unsafe {
        let ft = GetSystemTimeAsFileTime();
        ((ft.dwHighDateTime as i64) << 32) | (ft.dwLowDateTime as u32 as i64)
    }
}

/// Query the currently active Windows media session (Spotify, browser, etc.),
/// including real playback timeline position and total duration.
pub fn poll_media_info() -> MediaInfo {
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return MediaInfo::default();
    };
    let Ok(mgr) = op.get() else {
        return MediaInfo::default();
    };
    let Ok(session) = mgr.GetCurrentSession() else {
        return MediaInfo::default();
    };

    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|p| p.PlaybackStatus())
        .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);

    let (title, artist) = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok())
        .map(|props| {
            let t = props.Title().map(|s| s.to_string()).unwrap_or_default();
            let a = props.Artist().map(|s| s.to_string()).unwrap_or_default();
            (t, a)
        })
        .unwrap_or_default();

    let (position_ms, duration_ms, start_ticks) = session
        .GetTimelineProperties()
        .map(|tl| {
            let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
            let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
            let mut pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
            if is_playing {
                if let Ok(updated) = tl.LastUpdatedTime() {
                    let updated_ticks = updated.UniversalTime;
                    let now_ticks = now_utc_100ns();
                    if updated_ticks > 0 && now_ticks > updated_ticks {
                        let elapsed = now_ticks - updated_ticks;
                        // Sanity-cap extrapolated delta to 4 hours.
                        if elapsed < 4 * 3600 * 10_000_000 {
                            pos = pos.saturating_add(elapsed);
                        }
                    }
                }
            }
            let dur_ticks = (end - start).max(0);
            let rel_ticks = (pos - start).clamp(0, dur_ticks.max(0));
            (
                (rel_ticks / 10_000) as u64,
                (dur_ticks / 10_000) as u64,
                start,
            )
        })
        .unwrap_or((0, 0, 0));

    MediaInfo {
        title,
        artist,
        is_playing,
        has_session: true,
        position_ms,
        duration_ms,
        start_ticks,
    }
}

/// Fetch and decode the current media session's album art thumbnail to a square premultiplied BGRA32 bitmap.
pub fn fetch_album_art(target_size: u32) -> Option<IconBitmap> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let session = mgr.GetCurrentSession().ok()?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.get().ok()?;
    if loaded == 0 {
        return None;
    }
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    decode_image_bgra(&bytes, target_size)
}

pub fn send_media_command(cmd: MediaCommand) {
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return;
    };
    let Ok(mgr) = op.get() else { return };
    let Ok(session) = mgr.GetCurrentSession() else {
        return;
    };
    let _ = match cmd {
        MediaCommand::TogglePlayPause => session.TryTogglePlayPauseAsync(),
        MediaCommand::Next => session.TrySkipNextAsync(),
        MediaCommand::Previous => session.TrySkipPreviousAsync(),
    };
}

/// Seek the active media session to `position_ms` (relative to track start).
pub fn seek_media_ms(position_ms: u64) {
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return;
    };
    let Ok(mgr) = op.get() else { return };
    let Ok(session) = mgr.GetCurrentSession() else {
        return;
    };
    let start_ticks = session
        .GetTimelineProperties()
        .and_then(|tl| tl.StartTime())
        .map(|t| t.Duration)
        .unwrap_or(0);
    let target_ticks = start_ticks.saturating_add((position_ms as i64).saturating_mul(10_000));
    let _ = session.TryChangePlaybackPositionAsync(target_ticks);
}
