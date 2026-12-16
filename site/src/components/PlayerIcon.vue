<script setup lang="ts">
defineProps<{
  name: "previous" | "play" | "pause" | "next" | "repeat-all" | "repeat-one" | "shuffle" | "volume-low" | "volume-high";
}>();
</script>

<template>
  <svg class="player-icon" viewBox="0 0 24 24" aria-hidden="true">
    <template v-if="name === 'previous'">
      <path d="M5 5h2v14H5zM19 5.4v13.2L8.5 12z" />
    </template>
    <path v-else-if="name === 'play'" d="M7 4.8v14.4L19 12z" />
    <template v-else-if="name === 'pause'">
      <path d="M6.5 5h4v14h-4zM13.5 5h4v14h-4z" />
    </template>
    <template v-else-if="name === 'next'">
      <path d="M17 5h2v14h-2zM5 5.4v13.2L15.5 12z" />
    </template>
    <template v-else-if="name === 'repeat-all' || name === 'repeat-one'">
      <path fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8" d="M17.5 6H7.7A4.2 4.2 0 0 0 4 8.2M17.5 6l-2.3-2.3M17.5 6l-2.3 2.3M6.5 18h9.8a4.2 4.2 0 0 0 3.7-2.2M6.5 18l2.3 2.3M6.5 18l2.3-2.3" />
      <text v-if="name === 'repeat-one'" x="12" y="15" text-anchor="middle">1</text>
    </template>
    <template v-else-if="name === 'shuffle'">
      <path fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8" d="M4 7h2.1c4.8 0 6.9 10 11.8 10H20M17.4 14.4 20 17l-2.6 2.6M4 17h2.1c2.1 0 3.6-1.9 5-4M14.2 7.8c1.1-.6 2.3-.8 3.7-.8H20M17.4 4.4 20 7l-2.6 2.6" />
    </template>
    <template v-else>
      <path d="M4 9v6h4l5 4V5L8 9z" />
      <path v-if="name === 'volume-high'" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.7" d="M16 8.2a5 5 0 0 1 0 7.6M18.5 5.8a8.2 8.2 0 0 1 0 12.4" />
      <path v-else fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.7" d="M16 9a4 4 0 0 1 0 6" />
    </template>
  </svg>
</template>
