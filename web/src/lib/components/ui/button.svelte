<script lang="ts">
  import { Button as UIButton } from '@ui-sdk/svelte/button';
  import type { Snippet } from 'svelte';
  import { cn } from '$lib/utils';
  import { MOTION_CLASS } from '$lib/motion';

  type Variant = 'default' | 'primary' | 'ghost' | 'danger' | 'outline';
  type Size = 'sm' | 'md' | 'lg';
  let {
    variant = 'default',
    size = 'md',
    class: className = '',
    type = 'button',
    disabled = false,
    title,
    'aria-label': ariaLabel,
    onclick,
    children
  }: {
    variant?: Variant;
    size?: Size;
    class?: string;
    type?: 'button' | 'submit' | 'reset';
    disabled?: boolean;
    title?: string;
    'aria-label'?: string;
    onclick?: (event: MouseEvent) => unknown;
    children?: Snippet;
  } = $props();

  const variantClass: Record<Variant, string> = {
    default: '',
    primary: 'btn-pri',
    ghost: 'btn-ghost',
    danger: 'btn-danger',
    outline: 'btn-outline'
  };
  const sizeClass: Record<Size, string> = { sm: 'btn-sm', md: '', lg: 'btn-lg' };
</script>

<UIButton
  class={cn('btn', MOTION_CLASS.press, variantClass[variant], sizeClass[size], className)}
  {type}
  {disabled}
  {title}
  aria-label={ariaLabel}
  onclick={(event) => {
    onclick?.(event);
  }}
>
  {@render children?.()}
</UIButton>
