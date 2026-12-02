<script lang="ts">
	import type { Span } from '#lib/legal.js';
	import type { PageProps } from './$types';

	/** Testo legale della piattaforma (DPA, termini di servizio), da leggere prima di accettarlo. */
	let { data }: PageProps = $props();
	const title = $derived(data.blocks.find((b) => b.kind === 'h1'));
</script>

{#snippet text(spans: Span[])}
	{#each spans as s, i (i)}{#if s.bold}<strong>{s.text}</strong>{:else}{s.text}{/if}{/each}
{/snippet}

<svelte:head>
	<title>{title && 'spans' in title ? title.spans.map((s) => s.text).join('') : ''}</title>
</svelte:head>

<main class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-10 text-[15px] leading-relaxed">
	{#each data.blocks as b, i (i)}
		{#if b.kind === 'h1'}
			<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">
				{@render text(b.spans)}
			</h1>
		{:else if b.kind === 'h2'}
			<h2 class="mt-4 text-lg font-semibold">{@render text(b.spans)}</h2>
		{:else if b.kind === 'note'}
			<p class="rounded-lg border bg-muted/50 px-4 py-3 text-sm text-muted-foreground">
				{@render text(b.spans)}
			</p>
		{:else if b.kind === 'list'}
			<ul class="flex list-disc flex-col gap-1 pl-5">
				{#each b.items as item, j (j)}<li>{@render text(item)}</li>{/each}
			</ul>
		{:else}
			<p>{@render text(b.spans)}</p>
		{/if}
	{/each}
</main>
