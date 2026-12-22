<script setup lang="ts">
import { withBase } from "vitepress";

/** A picture of the app that follows the page's light or dark look. */
defineProps<{ name: string; alt: string }>();
</script>

<template>
  <img
    class="shot only-light"
    :src="withBase(`/images/${name}-light.png`)"
    :alt="alt"
    width="1280"
    height="800"
    loading="lazy"
  />
  <img
    class="shot only-dark"
    :src="withBase(`/images/${name}-dark.png`)"
    :alt="alt"
    width="1280"
    height="800"
    loading="lazy"
  />
</template>
