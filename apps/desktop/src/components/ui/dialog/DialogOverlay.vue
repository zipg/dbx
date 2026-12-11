<script setup lang="ts">
import type { DialogOverlayProps } from "reka-ui";
import type { HTMLAttributes } from "vue";
import { reactiveOmit } from "@vueuse/core";
import { DialogOverlay } from "reka-ui";
import { cn } from "@/lib/common/utils";
import { isTauriRuntime } from "@/lib/backend/tauriRuntime";

const props = defineProps<DialogOverlayProps & { class?: HTMLAttributes["class"] }>();

const delegatedProps = reactiveOmit(props, "class");
const isDesktop = isTauriRuntime();

async function startWindowDrag(event: PointerEvent) {
  if (!isDesktop || event.button !== 0) return;
  event.preventDefault();
  event.stopPropagation();
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const currentWindow = getCurrentWindow();
  const shellDialogBridge = typeof window !== "undefined" ? (window as unknown as { __DBX_SHELL__?: { toggleMaximize?: () => void } }).__DBX_SHELL__ : undefined;
  if (shellDialogBridge) {
    if (event.detail >= 2) shellDialogBridge.toggleMaximize?.();
    return; // 拖动由外壳的 data-tauri-drag-region 监听统一处理
  }
  if (event.detail >= 2) {
    await currentWindow.toggleMaximize().catch(() => {});
    return;
  }
  await currentWindow.startDragging().catch(() => {});
}
</script>

<template>
  <DialogOverlay data-slot="dialog-overlay" v-bind="delegatedProps" :class="cn('data-open:animate-in data-closed:animate-out data-closed:fade-out-0 data-open:fade-in-0 bg-black/25 dark:bg-background/70 duration-100 fixed inset-0 isolate z-50', props.class)">
    <div v-if="isDesktop || Boolean(shellDialogBridge)" aria-hidden="true" class="fixed inset-x-0 top-0 h-10 pointer-events-auto" data-tauri-drag-region @pointerdown="startWindowDrag" />
    <slot />
  </DialogOverlay>
</template>
