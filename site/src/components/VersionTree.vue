<script setup lang="ts">
import type { SiteVersion } from "../types";
import { playSong } from "../store";

defineProps<{ versions: SiteVersion[] }>();
</script>

<template>
  <f7-list class="version-list" dividers-ios strong-ios inset-ios>
    <template v-for="version in versions" :key="version.song.uid">
      <f7-list-item
        :title="version.song.title || '未命名版本'"
        :subtitle="version.label || (version.kind === 'language' ? '語言版本' : 'Style 版本')"
        :link="`/song/${encodeURIComponent(version.song.uid)}/`"
        transition="f7-dive"
      >
        <template #media>
          <span class="version-cover-thumb">
            <img v-if="version.song.cover" :src="version.song.cover" :alt="version.song.title || '版本封面'" loading="lazy" />
            <span v-else>♪</span>
          </span>
        </template>
        <template #after>
          <f7-button v-if="version.song.audio" small fill @click.stop.prevent="playSong(version.song.uid)">播放</f7-button>
        </template>
      </f7-list-item>
      <li v-if="version.variants.length" class="nested-versions">
        <VersionTree :versions="version.variants" />
      </li>
    </template>
  </f7-list>
</template>
