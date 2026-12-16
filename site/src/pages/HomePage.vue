<script setup lang="ts">
import { computed } from "vue";
import VersionTree from "../components/VersionTree.vue";
import { library, playSong, songs } from "../store";

const workCount = computed(() => library.value.works.length);
const songCount = computed(() => songs.value.length);
</script>

<template>
  <f7-page name="library">
    <f7-navbar title="Suno 作品集" large />

    <f7-block class="library-intro">
      <p>歌曲、文化轉譯與不同編曲版本</p>
      <span>{{ workCount }} 個根作品 · {{ songCount }} 首歌曲</span>
    </f7-block>

    <f7-block v-if="!workCount" strong inset>這次匯出沒有作品。</f7-block>

    <f7-list
      v-else
      media-list
      inset-ios
      strong-ios
      dividers-ios
      class="library-work-list"
    >
      <template v-for="work in library.works" :key="work.primary.uid">
        <f7-list-item
          :title="work.primary.title || '未命名歌曲'"
          :subtitle="work.primary.created_at"
          :text="work.primary.caption"
          :link="`/song/${encodeURIComponent(work.primary.uid)}/`"
          transition="f7-dive"
          chevron-center
        >
          <template #media>
            <span class="library-cover-thumb">
              <img
                v-if="work.primary.cover"
                :src="work.primary.cover"
                :alt="work.primary.title || '作品封面'"
                loading="lazy"
              />
              <span v-else>♪</span>
            </span>
          </template>
          <template #after>
            <f7-button
              v-if="work.primary.audio"
              small
              fill
              round
              aria-label="播放"
              @click.stop.prevent="playSong(work.primary.uid)"
            >播放</f7-button>
          </template>
        </f7-list-item>

        <f7-list-item
          v-if="work.variants.length"
          accordion-item
          :title="`版本分支（${work.variants.length}）`"
          class="library-version-toggle"
        >
          <f7-accordion-content>
            <VersionTree :versions="work.variants" />
          </f7-accordion-content>
        </f7-list-item>
      </template>
    </f7-list>
  </f7-page>
</template>
