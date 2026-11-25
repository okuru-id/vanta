<script setup lang="ts">
import { Building2, Network, Terminal, Waypoints } from "@lucide/vue";
import type { Kind } from "@/types";

defineProps<{ kind: Kind }>();
</script>

<template>
  <Building2 v-if="kind === 'fortigate'" />
  <Terminal v-else-if="kind === 'ssh_exit'" />
  <Waypoints v-else-if="kind === 'wireguard'" />
  <Network v-else />
</template>
