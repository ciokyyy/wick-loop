<script lang="ts">
  import { Toast, ToastAction, ToastClose, ToastDescription, ToastRegion, ToastTitle } from '@ui-sdk/svelte/toast';
  import X from '@lucide/svelte/icons/x';
  import { popPanel } from '$lib/motion';

  const query = '(max-width: 639px)';
  let mobile = $state(
    typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia(query).matches
  );

  $effect(() => {
    if (typeof window.matchMedia !== 'function') return;
    const media = window.matchMedia(query);
    const sync = () => (mobile = media.matches);
    sync();
    media.addEventListener('change', sync);
    return () => media.removeEventListener('change', sync);
  });
</script>

<ToastRegion side={mobile ? 'top' : 'bottom'} align={mobile ? 'center' : 'end'} class="ui-toast-region">
  <Toast class="ui-toast">
    <div class="ui-toast-body" transition:popPanel|global>
      <ToastTitle class="ui-toast-title" />
      <ToastDescription class="ui-toast-description" />
    </div>
    <ToastAction class="ui-toast-action" />
    <ToastClose class="ui-toast-close" aria-label="Dismiss notification">
      <X class="size-3.5" aria-hidden="true" />
    </ToastClose>
  </Toast>
</ToastRegion>
