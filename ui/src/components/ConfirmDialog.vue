<script setup lang="ts">
import {
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogOverlay,
  AlertDialogPortal,
  AlertDialogRoot,
  AlertDialogTitle,
} from "reka-ui";
import { Button } from "@/components/ui/button";
import { answer, question } from "@/lib/confirm";
import { t } from "@/lib/i18n";
</script>

<template>
  <!-- Fokus awal di Batal, dan Esc = batal. -->
  <AlertDialogRoot :open="!!question" @update:open="(open) => open || answer(false)">
    <AlertDialogPortal>
      <AlertDialogOverlay class="fixed inset-0 z-50 animate-in bg-black/60 fade-in-0" />
      <AlertDialogContent
        v-if="question"
        class="fixed top-1/2 left-1/2 z-50 grid max-h-[calc(100vh-2rem)] w-[calc(100vw-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 animate-in gap-2 overflow-y-auto rounded-[15px] border bg-card p-6 text-card-foreground shadow-lg outline-none fade-in-0 zoom-in-95"
      >
        <AlertDialogTitle class="font-display text-lg font-bold break-words">{{ question.title }}</AlertDialogTitle>
        <AlertDialogDescription class="text-sm leading-relaxed break-words text-muted-foreground">
          {{ question.description }}
        </AlertDialogDescription>
        <div class="mt-4 flex justify-end gap-2">
          <AlertDialogCancel as-child>
            <Button variant="outline" class="rounded-[9px]">{{ t("Batal", "Cancel") }}</Button>
          </AlertDialogCancel>
          <!-- Bukan AlertDialogAction: itu ikut menutup modal, yang dianggap batal. -->
          <Button :variant="question.destructive ? 'destructive' : 'default'" class="rounded-[9px] font-bold" @click="answer(true)">
            {{ question.action }}
          </Button>
        </div>
      </AlertDialogContent>
    </AlertDialogPortal>
  </AlertDialogRoot>
</template>
