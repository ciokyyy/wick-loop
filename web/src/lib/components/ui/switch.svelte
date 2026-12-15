<script lang="ts">
  import { Switch as UISwitch, SwitchThumb } from '@ui-sdk/svelte/switch';

  let {
    checked = $bindable(false),
    disabled = false,
    label,
    title,
    onchange
  }: {
    checked?: boolean;
    disabled?: boolean;
    label: string;
    title?: string;
    onchange?: (checked: boolean) => void;
  } = $props();
</script>

<UISwitch
  bind:checked
  {disabled}
  {title}
  aria-label={label}
  class="switch"
  onCheckedChange={(next) => onchange?.(next)}
>
  <SwitchThumb class="switch-thumb" />
</UISwitch>
