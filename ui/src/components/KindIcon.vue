<script setup lang="ts">
import { Bird, Building2, KeyRound, Network, Terminal, Waypoints } from "@lucide/vue";
import type { Kind } from "@/types";

defineProps<{ kind: Kind }>();
</script>

<template>
  <Building2 v-if="kind === 'fortigate'" />
  <Terminal v-else-if="kind === 'ssh_exit'" />
  <Waypoints v-else-if="kind === 'wireguard'" />
  <KeyRound v-else-if="kind === 'openvpn'" />
  <Bird v-else-if="kind === 'netbird'" />
  <Network v-else />
</template>
