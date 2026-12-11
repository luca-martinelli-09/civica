<script lang="ts" module>
	/** Un passo del percorso: senza `href` è la pagina corrente. */
	export type Crumb = { label: string; href?: string };
</script>

<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import * as Breadcrumb from '#lib/components/ui/breadcrumb/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Il percorso in cima alle pagine di dettaglio, modifica, creazione e impostazioni, con i nomi
	 * veri degli oggetti. Sul telefono resta solo il genitore diretto.
	 */
	let { items, current }: { items: Crumb[]; current: string } = $props();
	const last = $derived(items.length - 1);
</script>

<Breadcrumb.Root aria-label={m.crumbs_label()}>
	<Breadcrumb.List class="text-sm">
		<Breadcrumb.Separator class="md:hidden"><ChevronLeftIcon /></Breadcrumb.Separator>
		{#each items as c, i (i)}
			<Breadcrumb.Item class={i < last ? 'hidden md:inline-flex' : ''}>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- chi chiama passa indirizzi da resolve() -->
				{#if c.href}<Breadcrumb.Link href={c.href}>{c.label}</Breadcrumb.Link>{:else}{c.label}{/if}
			</Breadcrumb.Item>
			<Breadcrumb.Separator class="hidden md:list-item" />
		{/each}
		<Breadcrumb.Item class="hidden min-w-0 md:inline-flex">
			<Breadcrumb.Page class="truncate text-muted-foreground">{current}</Breadcrumb.Page>
		</Breadcrumb.Item>
	</Breadcrumb.List>
</Breadcrumb.Root>
