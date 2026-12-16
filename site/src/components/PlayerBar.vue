<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import PlayerIcon from "./PlayerIcon.vue";
import TimedLyrics from "./TimedLyrics.vue";
import { currentSong, cyclePlaybackMode, playbackModeLabel, player, seekTo, setVolume, stepSong, togglePlayback } from "../store";

const emit = defineEmits<{ (event: "height-change", height: number): void }>();
const playerElement = ref<HTMLElement | null>(null);
let resizeObserver: ResizeObserver | null = null;

watch(playerElement, (element) => {
  resizeObserver?.disconnect();
  resizeObserver = null;
  if (!element) {
    emit("height-change", 0);
    return;
  }
  const reportHeight = () => emit("height-change", Math.ceil(element.getBoundingClientRect().height));
  reportHeight();
  resizeObserver = new ResizeObserver(reportHeight);
  resizeObserver.observe(element);
}, { flush: "post" });

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  emit("height-change", 0);
});

function formatTime(value: number) {
  if (!Number.isFinite(value) || value < 0) return "0:00";
  return `${Math.floor(value / 60)}:${String(Math.floor(value % 60)).padStart(2, "0")}`;
}

</script>

<template>
  <aside v-if="currentSong" ref="playerElement" class="player-bar safe-area-bottom">
    <div class="player-heading">
      <img v-if="currentSong.cover" :src="currentSong.cover" alt="" />
      <div class="player-title-stack">
        <f7-link :href="`/song/${encodeURIComponent(currentSong.uid)}/`" transition="f7-dive">{{ currentSong.title || "未命名歌曲" }}</f7-link>
        <span>正在播放</span>
      </div>
    </div>
    <TimedLyrics
      class="player-lyrics"
      :lines="currentSong.lyrics_timing?.lines ?? []"
      :current-time="player.currentTime"
      :fallback="currentSong.lyric.split('\n').find(Boolean) || ''"
    />
    <div class="player-transport">
      <f7-button round aria-label="上一首" @click="stepSong(-1)"><PlayerIcon name="previous" /></f7-button>
      <f7-button class="player-main-button" fill round :aria-label="player.playing ? '暫停' : '播放'" @click="togglePlayback">
        <PlayerIcon :name="player.playing ? 'pause' : 'play'" />
      </f7-button>
      <f7-button round aria-label="下一首" @click="stepSong(1)"><PlayerIcon name="next" /></f7-button>
      <f7-button class="player-mode-button" round :aria-label="playbackModeLabel(player.mode)" :title="playbackModeLabel(player.mode)" @click="cyclePlaybackMode">
        <PlayerIcon :name="player.mode === 'one' ? 'repeat-one' : player.mode === 'shuffle' ? 'shuffle' : 'repeat-all'" />
      </f7-button>
    </div>
    <div class="player-timeline">
      <span>{{ formatTime(player.currentTime) }}</span>
      <input class="player-seek" type="range" min="0" :max="player.duration || 0" step="0.05" :value="player.currentTime" aria-label="播放進度" @input="seekTo(Number(($event.target as HTMLInputElement).value))" />
      <span>{{ formatTime(player.duration) }}</span>
    </div>
    <label class="player-volume"><PlayerIcon name="volume-low" /><input type="range" min="0" max="1" step="0.01" :value="player.volume" aria-label="音量" @input="setVolume(Number(($event.target as HTMLInputElement).value))" /><PlayerIcon name="volume-high" /></label>
  </aside>
</template>
