<script setup lang="ts">
defineProps<{ dev?: boolean }>();
</script>

<template>
  <img v-if="dev" src="/vanta-dev.svg" alt="" aria-hidden="true" />
  <!-- Logo Bird Crest putih di atas squircle hitam, selaras dengan ikon aplikasi (src-tauri/icons/icon.png). -->
  <svg v-else viewBox="0 0 1000 1000" fill="none" aria-hidden="true">
    <rect x="20" y="20" width="960" height="960" rx="220" fill="#0b0b0d" stroke="#2e2e33" stroke-width="18" />
    <!-- Sisi kiri (perak lembut) -->
    <path d="M500 290L464 320L446 384L500 452Z" fill="#dce0e6" />
    <path d="M500 484L411 371L202 250L332 484L460 581L418 676L500 786Z" fill="#dce0e6" />
    <!-- Sisi kanan (putih bersih) -->
    <path d="M500 290L536 320L554 384L500 452Z" fill="#ffffff" />
    <path d="M500 484L589 371L798 250L668 484L540 581L582 676L500 786Z" fill="#ffffff" />
  </svg>
</template>
