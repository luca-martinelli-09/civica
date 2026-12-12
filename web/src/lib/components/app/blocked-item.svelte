<script lang="ts">
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';

	/** Una voce del menu ⋯ che qui non si può usare: l'azione spenta, con sotto il perché. */
	let { label, reason }: { label: string; reason: string } = $props();
</script>

<DropdownMenu.Item disabled class="flex-col items-start gap-0.5">
	<span>{label}</span>
	<span class="max-w-64 text-xs whitespace-normal text-muted-foreground">{reason}</span>
</DropdownMenu.Item>
