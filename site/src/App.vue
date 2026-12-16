<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import routes from "./routes";
import { currentSong, loadLibrary, loadError, ready } from "./store";
import PlayerBar from "./components/PlayerBar.vue";

const playerHeight = ref(0);

const params = {
  name: "Suno 作品集",
  theme: "ios",
  darkMode: true,
  routes,
  view: {
    preloadPreviousPage: true,
    restoreScrollTopOnBack: true,
    reloadPages: false,
  },
};

const initialUrl = computed(() => {
  const uid = new URLSearchParams(location.search).get("song")?.trim();
  return uid ? `/song/${encodeURIComponent(uid)}/` : "/";
});

onMounted(loadLibrary);
</script>

<template>
  <div class="site-layout" :class="{ 'player-active': currentSong }" :style="{ '--site-player-height': `${playerHeight}px` }">
    <f7-app v-bind="params">
      <f7-view v-if="ready && !loadError" main class="safe-areas" :url="initialUrl" />
      <f7-page v-else-if="loadError">
        <f7-navbar title="Suno 作品集" />
        <f7-block strong inset>無法載入作品資料：{{ loadError }}</f7-block>
      </f7-page>
      <div v-else class="preloader-shell"><f7-preloader /><span>正在載入作品集…</span></div>
      <PlayerBar @height-change="playerHeight = $event" />
    </f7-app>
  </div>
</template>
