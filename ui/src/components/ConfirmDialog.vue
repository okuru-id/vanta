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
import { DialogFooter } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { answer, question } from "@/lib/confirm";
import { t } from "@/lib/i18n";
</script>

<template>
  <!-- Fokus awal di Batal, dan Esc = batal.
       Mount portal hanya saat ada pertanyaan dan naikkan z-index agar selalu
       berada di atas Dialog lain (termasuk dalam urutan DOM DismissableLayer). -->
  <AlertDialogRoot v-if="question" :open="true" @update:open="(open) => open || answer(false)">
    <AlertDialogPortal>
      <AlertDialogOverlay
        data-slot="alert-dialog-overlay"
        class="fixed inset-x-0 top-[var(--app-header-height)] bottom-0 z-[60] animate-in bg-black/60 fade-in-0"
      />
      <AlertDialogContent
        class="fixed top-[calc(50%+var(--app-header-height)/2)] left-1/2 z-[60] flex max-h-[calc(100dvh-var(--app-header-height)-2rem)] flex-col w-[calc(100vw-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 animate-in gap-4 overflow-y-auto rounded-[15px] border bg-card p-6 text-card-foreground shadow-lg outline-none fade-in-0 zoom-in-95"
      >
        <div class="min-h-0 space-y-2 overflow-y-auto overscroll-contain">
          <AlertDialogTitle class="font-display text-lg font-bold">{{ question.title }}</AlertDialogTitle>
          <AlertDialogDescription class="text-sm leading-relaxed whitespace-pre-wrap text-muted-foreground">
            {{ question.description }}
          </AlertDialogDescription>
        </div>
        <DialogFooter class="shrink-0">
          <AlertDialogCancel as-child>
            <Button variant="outline">{{ t("Batal", "Cancel") }}</Button>
          </AlertDialogCancel>
          <!-- Bukan AlertDialogAction: itu ikut menutup modal, yang dianggap batal. -->
          <Button :variant="question.destructive ? 'destructive' : 'default'" @click="answer(true)">
            {{ question.action }}
          </Button>
        </DialogFooter>
      </AlertDialogContent>
    </AlertDialogPortal>
  </AlertDialogRoot>
</template>
