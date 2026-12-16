<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { f7ready } from "framework7-vue";
import VersionTree from "../components/VersionTree.vue";
import { currentSong, findSong, LYRIC_LEAD_SECONDS, player, playSong, seekTo, shareSong, variantsForSong } from "../store";

const props = defineProps<{ uid: string }>();
const song = computed(() => findSong(props.uid));
const variants = computed(() => variantsForSong(props.uid));
const displayCovers = computed(() => {
  const covers = song.value?.covers ?? [];
  const selectedIndex = covers.findIndex((cover) => cover.selected);
  if (selectedIndex <= 0) return covers;
  return [covers[selectedIndex], ...covers.slice(0, selectedIndex), ...covers.slice(selectedIndex + 1)];
});
const photoBrowserPhotos = computed(() => displayCovers.value.map((cover) => cover.src));
const photoBrowser = ref<{ open: (index?: number) => unknown } | null>(null);
const coverSwiperElement = ref<HTMLElement | null>(null);
let coverSwiper: { destroy: (deleteInstance?: boolean, cleanStyles?: boolean) => void } | null = null;

const activeLineIndex = computed(() => {
  if (!song.value?.lyrics_timing || currentSong.value?.uid !== song.value.uid) return -1;
  const lines = song.value.lyrics_timing.lines;
  const displayTime = player.currentTime + LYRIC_LEAD_SECONDS;
  let best = -1;
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index];
    if (line.start_s > displayTime) continue;
    if (
      best < 0 ||
      line.start_s > lines[best].start_s ||
      (line.start_s === lines[best].start_s && line.end_s < lines[best].end_s)
    ) best = index;
  }
  return best;
});

async function playFromLine(start: number) {
  if (!song.value?.audio) return;
  await playSong(song.value.uid);
  seekTo(start);
}

function initializeCoverSwiper() {
  void nextTick(() => {
    f7ready((app) => {
      coverSwiper?.destroy(true, true);
      coverSwiper = null;

      const element = coverSwiperElement.value;
      if (!element || !displayCovers.value.length) return;

      coverSwiper = app.swiper.create(element, {
        initialSlide: 0,
        slidesPerView: 1,
        spaceBetween: 12,
        pagination: {
          el: element.querySelector<HTMLElement>(".swiper-pagination"),
          clickable: true,
        },
      });
    });
  });
}

function openCover(index: number) {
  photoBrowser.value?.open(index);
}

function setPhotoBrowserOpen(open: boolean) {
  document.documentElement.classList.toggle("photo-browser-open", open);
}

onMounted(() => {
  initializeCoverSwiper();
});
watch(() => [props.uid, displayCovers.value.length], initializeCoverSwiper);
onBeforeUnmount(() => {
  coverSwiper?.destroy(true, true);
  coverSwiper = null;
  setPhotoBrowserOpen(false);
});
</script>

<template>
  <f7-page name="song">
    <f7-navbar :title="song?.title || '作品'" back-link="作品集" />
    <f7-block v-if="!song" strong inset>找不到這首作品。</f7-block>

    <main v-else class="song-page-shell">
      <section class="cover-carousel" aria-label="封面版本">
        <div
          v-if="displayCovers.length"
          :key="song.uid"
          ref="coverSwiperElement"
          class="cover-swiper swiper"
        >
          <div class="swiper-wrapper">
            <div v-for="(cover, index) in displayCovers" :key="cover.src" class="swiper-slide">
              <button class="cover-slide-button" type="button" @click="openCover(index)">
                <img :src="cover.src" :alt="`封面版本 ${index + 1}`" />
                <span class="cover-position">{{ index + 1 }} / {{ displayCovers.length }}</span>
                <span v-if="cover.selected" class="current-cover-badge">目前使用</span>
              </button>
            </div>
          </div>
          <div v-if="displayCovers.length > 1" class="swiper-pagination" />
        </div>
        <div v-else class="cover-empty">沒有封面</div>
      </section>

      <f7-block class="song-heading">
        <h1>{{ song.title || "未命名歌曲" }}</h1>
        <p v-if="song.created_at">{{ song.created_at }}</p>
        <f7-segmented strong class="song-actions">
          <f7-button v-if="song.audio" large fill @click="playSong(song.uid)">播放</f7-button>
          <f7-button v-if="displayCovers.length" large @click="openCover(0)">檢視封面</f7-button>
          <f7-button large @click="shareSong(song)">分享</f7-button>
        </f7-segmented>
      </f7-block>

      <template v-if="song.caption">
        <f7-block-title>作品簡介</f7-block-title>
        <f7-block strong inset class="caption-block">{{ song.caption }}</f7-block>
      </template>

      <f7-block-title>歌詞</f7-block-title>
      <f7-block strong inset class="lyric-block" :class="{ 'has-timing': song.lyrics_timing?.lines.length }">
        <div
          v-if="song.lyrics_timing?.lines.length"
          class="synced-lyric-flow"
        >
          <button
            v-for="(line, lineIndex) in song.lyrics_timing.lines"
            :key="`${line.start_s}-${lineIndex}`"
            type="button"
            :data-lyric-index="lineIndex"
            class="synced-lyric-row"
            :class="{ active: lineIndex === activeLineIndex }"
            :disabled="!song.audio"
            :title="song.audio ? '從這句開始播放' : ''"
            @click="playFromLine(line.start_s)"
          >
            <span class="synced-lyric-text">{{ line.text || line.words.map((word) => word.text).join("") }}</span>
          </button>
        </div>
        <pre v-else>{{ song.lyric || "沒有可用的字幕歌詞" }}</pre>
      </f7-block>

      <template v-if="variants.length">
        <f7-block-title>衍生版本</f7-block-title>
        <VersionTree :versions="variants" />
      </template>

      <f7-photo-browser
        ref="photoBrowser"
        :photos="photoBrowserPhotos"
        :thumbs="photoBrowserPhotos"
        type="standalone"
        theme="dark"
        :navbar-show-count="true"
        navbar-of-text="/"
        popup-close-link-text="關閉"
        :swipe-to-close="false"
        :exposition="true"
        :swiper="{
          initialSlide: 0,
          zoom: { enabled: true, minRatio: 1, maxRatio: 5 },
        }"
        @photobrowser:open="setPhotoBrowserOpen(true)"
        @photobrowser:closed="setPhotoBrowserOpen(false)"
      />
    </main>
  </f7-page>
</template>
