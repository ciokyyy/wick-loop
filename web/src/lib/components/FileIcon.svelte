<script lang="ts">
  import { getIcon } from 'material-file-icons';
  import { fileName } from '$lib/fileEmbeds';
  let { path }: { path: string } = $props();
  const icon = $derived(getIcon(fileName(path)));
</script>

<span class="md-file-icon shrink-0" aria-hidden="true" data-file-icon={icon.name}>{@html icon.svg}</span>
