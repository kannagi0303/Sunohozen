import { computed, reactive, ref } from "vue";
import type { LyricLineTiming, SiteLibrary, SiteSong, SiteVersion } from "./types";

export const library = ref<SiteLibrary>({ works: [] });
export const ready = ref(false);
export const loadError = ref("");

function appendVersions(versions: SiteVersion[], output: SiteSong[]) {
  for (const version of versions) {
    output.push(version.song);
    appendVersions(version.variants, output);
  }
}

export const songs = computed(() => {
  const output: SiteSong[] = [];
  for (const work of library.value.works) {
    output.push(work.primary);
    appendVersions(work.variants, output);
  }
  return output;
});

export function findSong(uid: string) {
  return songs.value.find((song) => song.uid === uid) ?? null;
}

export function variantsForSong(uid: string) {
  const visit = (versions: SiteVersion[]): SiteVersion[] | null => {
    for (const version of versions) {
      if (version.song.uid === uid) return version.variants;
      const found = visit(version.variants);
      if (found) return found;
    }
    return null;
  };
  for (const work of library.value.works) {
    if (work.primary.uid === uid) return work.variants;
    const found = visit(work.variants);
    if (found) return found;
  }
  return [];
}

export async function loadLibrary() {
  try {
    const response = await fetch("./data/library.json", { cache: "no-store" });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    library.value = await response.json() as SiteLibrary;
  } catch (error) {
    loadError.value = error instanceof Error ? error.message : String(error);
  } finally {
    ready.value = true;
  }
}

const audio = new Audio();
audio.preload = "metadata";
let screenWakeLock: WakeLockSentinel | null = null;
export type PlaybackMode = "all" | "one" | "shuffle";

export const player = reactive({
  uid: "",
  playing: false,
  currentTime: 0,
  duration: 0,
  volume: 0.75,
  mode: "all" as PlaybackMode,
});

export const currentSong = computed(() => findSong(player.uid));
export const playableSongs = computed(() => songs.value.filter((song) => Boolean(song.audio)));
export const LYRIC_LEAD_SECONDS = 0.2;

function updateSystemPlaybackState() {
  if (!("mediaSession" in navigator)) return;
  navigator.mediaSession.playbackState = audio.paused ? "paused" : "playing";
}

async function requestScreenWakeLock() {
  if (!("wakeLock" in navigator) || document.visibilityState !== "visible" || screenWakeLock) return;
  try {
    screenWakeLock = await navigator.wakeLock.request("screen");
    screenWakeLock.addEventListener("release", () => { screenWakeLock = null; }, { once: true });
  } catch {
    screenWakeLock = null;
  }
}

function releaseScreenWakeLock() {
  const wakeLock = screenWakeLock;
  screenWakeLock = null;
  if (wakeLock) void wakeLock.release();
}

function updateSystemMetadata(song: SiteSong) {
  if (!("mediaSession" in navigator)) return;
  registerSystemActionHandlers();
  const artwork = song.cover
    ? [{ src: new URL(song.cover, location.href).href, type: "image/jpeg" }]
    : [];
  navigator.mediaSession.metadata = new MediaMetadata({
    title: song.title || "未命名歌曲",
    artist: song.caption || "Suno 作品集",
    album: "Suno 作品集",
    artwork,
  });
}

audio.addEventListener("play", () => {
  player.playing = true;
  void requestScreenWakeLock();
  updateSystemPlaybackState();
});
audio.addEventListener("pause", () => {
  player.playing = false;
  releaseScreenWakeLock();
  updateSystemPlaybackState();
});
audio.addEventListener("timeupdate", () => {
  player.currentTime = audio.currentTime;
  updateSystemPlaybackState();
});
audio.addEventListener("durationchange", () => {
  player.duration = Number.isFinite(audio.duration) ? audio.duration : 0;
  updateSystemPlaybackState();
});
audio.addEventListener("ended", () => {
  if (player.mode === "one") {
    seekTo(0);
    void audio.play();
    return;
  }
  stepSong(1);
});

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible" && !audio.paused) void requestScreenWakeLock();
});

function registerSystemActionHandlers() {
  if (!("mediaSession" in navigator)) return;
  // iOS may prefer ±10 second controls whenever these actions remain registered.
  navigator.mediaSession.setActionHandler("seekbackward", null);
  navigator.mediaSession.setActionHandler("seekforward", null);
  navigator.mediaSession.setActionHandler("play", () => { void audio.play(); });
  navigator.mediaSession.setActionHandler("pause", () => { audio.pause(); });
  navigator.mediaSession.setActionHandler("previoustrack", () => { stepSong(-1); });
  navigator.mediaSession.setActionHandler("nexttrack", () => { stepSong(1); });
  navigator.mediaSession.setActionHandler("seekto", (details) => {
    if (typeof details.seekTime === "number") seekTo(details.seekTime);
  });
}

registerSystemActionHandlers();

export async function playSong(uid: string) {
  const song = findSong(uid);
  if (!song?.audio) return;
  if (player.uid !== uid) {
    player.uid = uid;
    player.currentTime = 0;
    player.duration = 0;
    audio.src = song.audio;
    updateSystemMetadata(song);
  }
  try {
    await audio.play();
  } catch {
    player.playing = false;
  }
}

export function togglePlayback() {
  if (!currentSong.value) {
    const first = playableSongs.value[0];
    if (first) void playSong(first.uid);
  } else if (audio.paused) {
    void audio.play();
  } else {
    audio.pause();
  }
}

export function stepSong(direction: number) {
  const list = playableSongs.value;
  if (!list.length) return;
  if (player.mode === "shuffle" && list.length > 1) {
    const candidates = list.filter((song) => song.uid !== player.uid);
    const random = candidates[Math.floor(Math.random() * candidates.length)];
    void playSong(random.uid);
    return;
  }
  const current = list.findIndex((song) => song.uid === player.uid);
  const next = current < 0 ? 0 : (current + direction + list.length) % list.length;
  void playSong(list[next].uid);
}

export function cyclePlaybackMode() {
  player.mode = player.mode === "all" ? "one" : player.mode === "one" ? "shuffle" : "all";
}

export function playbackModeLabel(mode: PlaybackMode) {
  if (mode === "one") return "單曲循環";
  if (mode === "shuffle") return "隨機循環";
  return "全曲循環";
}

export function seekTo(value: number) {
  if (!Number.isFinite(value)) return;
  audio.currentTime = Math.max(0, Math.min(value, player.duration || value));
  player.currentTime = audio.currentTime;
}

export function setVolume(value: number) {
  player.volume = Math.max(0, Math.min(1, value));
  audio.volume = player.volume;
}

export async function shareSong(song: SiteSong) {
  const url = new URL(location.href);
  url.search = "";
  url.hash = "";
  url.searchParams.set("song", song.uid);
  const shareData = {
    title: song.title || "Suno 作品",
    text: song.caption || song.title || "Suno 作品",
    url: url.href,
  };

  if (navigator.share) {
    try {
      await navigator.share(shareData);
      return;
    } catch (error) {
      if (error instanceof DOMException && error.name === "AbortError") return;
    }
  }

  if (navigator.clipboard) await navigator.clipboard.writeText(url.href);
}

export function activeLyricLine(lines: LyricLineTiming[], currentTime: number) {
  let best: LyricLineTiming | null = null;
  for (const line of lines) {
    if (currentTime < line.start_s || currentTime > line.end_s) continue;
    if (!best || line.start_s > best.start_s || (line.start_s === best.start_s && line.end_s < best.end_s)) best = line;
  }
  return best;
}
