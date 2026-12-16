<script setup lang="ts">
import { computed } from "vue";
import { activeLyricLine, LYRIC_LEAD_SECONDS } from "../store";
import type { LyricLineTiming } from "../types";

const props = withDefaults(defineProps<{
  lines: LyricLineTiming[];
  currentTime: number;
  fallback?: string;
}>(), {
  fallback: "",
});

const displayTime = computed(() => props.currentTime + LYRIC_LEAD_SECONDS);
const currentLine = computed(() => activeLyricLine(props.lines, displayTime.value));
const previousLine = computed(() => {
  let best: LyricLineTiming | null = null;
  for (const line of props.lines) {
    if (line.start_s > displayTime.value) continue;
    if (!best || line.start_s > best.start_s || (line.start_s === best.start_s && line.end_s < best.end_s)) best = line;
  }
  return best;
});
const displayedLine = computed(() => currentLine.value ?? previousLine.value);
const primaryFallback = computed(() => props.lines.length ? " " : props.fallback || " ");

function wordClass(start: number, end: number) {
  return {
    past: displayTime.value >= end,
    current: displayTime.value >= start && displayTime.value < end,
    future: displayTime.value < start,
  };
}
</script>

<template>
  <div class="timed-lyrics" aria-live="off">
    <div class="timed-lyric-line active">
      <template v-if="displayedLine?.words.length">
        <span
          v-for="(word, index) in displayedLine.words"
          :key="`${word.start_s}-${index}`"
          :class="wordClass(word.start_s, word.end_s)"
        >{{ word.text }}</span>
      </template>
      <template v-else>{{ displayedLine?.text || primaryFallback }}</template>
    </div>
  </div>
</template>
