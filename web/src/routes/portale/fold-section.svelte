<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import type { Snippet } from 'svelte';
	import Chip from '#lib/components/app/chip.svelte';

	/** Una sezione chiusa finché non la si apre (le iscrizioni concluse, le prenotazioni passate). */
	let { title, count, children }: { title: string; count: number; children: Snippet } = $props();
</script>

<details class="group flex flex-col gap-3">
	<summary
		class="flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-md outline-none focus-visible:ring-[3px] focus-visible:ring-ring [&::-webkit-details-marker]:hidden"
	>
		<ChevronRightIcon
			class="size-4 text-muted-foreground transition-transform group-open:rotate-90"
			aria-hidden="true"
		/>
		<h2 class="type-section">{title}</h2>
		<Chip tone="muted" class="tabular-nums">{count}</Chip>
	</summary>
	<div class="pt-3">{@render children()}</div>
</details>
