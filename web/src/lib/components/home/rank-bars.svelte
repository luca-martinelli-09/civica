<script lang="ts">
	import { number } from '#lib/format.js';

	/** Una classifica: nome e numero, con la barra in proporzione al primo. */
	let { rows }: { rows: { id: string; name: string; value: number; href?: string }[] } = $props();
	const top = $derived(Math.max(1, ...rows.map((r) => r.value)));
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- gli indirizzi vengono da resolve() di chi chiama -->
<ul class="flex flex-col gap-3">
	{#each rows as r (r.id)}
		<li class="flex flex-col gap-1 text-sm">
			<span class="flex justify-between gap-3">
				{#if r.href}
					<a class="truncate underline-offset-4 hover:underline" href={r.href}>{r.name}</a>
				{:else}<span class="truncate">{r.name}</span>{/if}
				<span class="font-medium tabular-nums">{number(r.value)}</span>
			</span>
			<span class="h-1.5 overflow-hidden rounded-full bg-muted" aria-hidden="true">
				<span class="block h-full rounded-full bg-primary" style:width={`${(r.value / top) * 100}%`}
				></span>
			</span>
		</li>
	{/each}
</ul>
