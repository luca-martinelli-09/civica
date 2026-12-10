<script lang="ts">
	import CheckIcon from '@lucide/svelte/icons/check';
	import { toasts } from '#lib/toast.svelte.js';
</script>

<!-- sempre nella pagina, così il lettore di schermo annuncia ciò che vi compare -->
<div
	role="status"
	aria-live="polite"
	class="pointer-events-none fixed inset-x-0 top-14 z-[60] flex flex-col items-center gap-2 px-4 sm:top-auto sm:bottom-4"
>
	{#each toasts as t (t.id)}
		<p
			class="flex animate-in items-center gap-2 rounded-lg bg-foreground px-3 py-2 text-sm text-background shadow-lg fade-in slide-in-from-top-2 sm:slide-in-from-bottom-2"
		>
			<CheckIcon class="size-4" aria-hidden="true" />
			{t.text}
		</p>
	{/each}
</div>
