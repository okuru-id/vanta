<script setup lang="ts">
import { Bird, Building2, Network, Terminal, Waypoints } from "@lucide/vue";
import type { Kind } from "@/types";

defineProps<{ kind: Kind }>();
</script>

<template>
  <Building2 v-if="kind === 'fortigate'" />
  <Terminal v-else-if="kind === 'ssh_exit'" />
  <Waypoints v-else-if="kind === 'wireguard'" />
  <Bird v-else-if="kind === 'netbird'" />
  <Network v-else />
</template>
