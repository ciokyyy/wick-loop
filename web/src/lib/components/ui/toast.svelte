<script lang="ts">
  import { Toast, ToastAction, ToastClose, ToastDescription, ToastRegion, ToastTitle } from '@ui-sdk/svelte/toast';
  import X from '@lucide/svelte/icons/x';
  import { popPanel } from '$lib/motion';
</script>

<ToastRegion side="bottom" align="end" class="ui-toast-region">
  <Toast class="ui-toast">
    <div class="ui-toast-body" transition:popPanel>
      <ToastTitle class="ui-toast-title" />
      <ToastDescription class="ui-toast-description" />
    </div>
    <ToastAction class="ui-toast-action" />
    <ToastClose class="ui-toast-close" aria-label="Dismiss notification">
      <X class="size-3.5" aria-hidden="true" />
    </ToastClose>
  </Toast>
</ToastRegion>
