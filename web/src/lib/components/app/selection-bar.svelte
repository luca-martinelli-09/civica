<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fly } from 'svelte/transition';
	import XIcon from '@lucide/svelte/icons/x';
	import { ApiError } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { useSidebar } from '#lib/components/ui/sidebar/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';

	/**
	 * Le azioni sugli elementi spuntati: una barra che galleggia in basso al centro dell'area dei
	 * contenuti, solo finché c'è qualcosa di selezionato.
	 */
	let {
		count,
		label,
		onclear,
		children,
		total,
		onall
	}: {
		count: number;
		/** Il conteggio da mostrare, es. «Soci selezionati: 2». */
		label: string;
		onclear: () => void;
		children: Snippet;
		/** Elenco a pagine: le righe che rispettano i filtri, in tutte le pagine. */
		total?: number;
		/** Seleziona tutte le righe filtrate (con `total`): «Seleziona tutti i N». */
		onall?: () => void | Promise<void>;
	} = $props();

	const all = $derived(total !== undefined && total > 0 && count >= total);
	const shown = $derived(all ? m.table_selected_matching({ count: total! }) : label);
	let busy = $state(false);
	let error = $state<string | null>(null);
	async function selectAll() {
		busy = true;
		error = null;
		try {
			await onall?.();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			busy = false;
		}
	}

	const sidebar = useSidebar();

	// finché la barra è aperta, il focus da tastiera non finisce sotto di lei e le ultime righe
	// restano raggiungibili: spazio in fondo al contenuto, non in mezzo alla pagina
	$effect(() => {
		if (count === 0) return;
		const root = document.documentElement;
		const content = document.getElementById('contenuto');
		root.style.scrollPaddingBottom = '6rem';
		content?.style.setProperty('padding-bottom', '6rem');
		return () => {
			root.style.removeProperty('scroll-padding-bottom');
			content?.style.removeProperty('padding-bottom');
		};
	});
</script>

<!-- sempre presente, perché i lettori di schermo annuncino il conteggio quando cambia -->
<span class="sr-only" aria-live="polite">{count > 0 ? shown : ''}</span>

{#if count > 0}
	<div
		role="toolbar"
		aria-label={shown}
		transition:fly={{ y: 16, duration: 150 }}
		class={cn(
			// sul telefono occupa la larghezza, con le azioni che scorrono di lato invece di impilarsi
			'fixed inset-x-4 bottom-4 z-40 flex items-center gap-2 rounded-xl border bg-popover py-2 pr-2 pl-4 text-popover-foreground shadow-lg sm:inset-x-auto sm:bottom-6 sm:left-1/2 sm:max-w-[calc(100vw-2rem)] sm:-translate-x-1/2 sm:flex-wrap',
			sidebar.open && 'md:left-[calc(50%+var(--sidebar-width)/2)]'
		)}
	>
		<span class="shrink-0 text-sm font-medium tabular-nums">{shown}</span>
		{#if onall && total !== undefined && count < total}
			<Button size="sm" variant="link" class="shrink-0 px-1" disabled={busy} onclick={selectAll}>
				{m.table_select_matching({ count: total })}
			</Button>
		{/if}
		{#if error}<span role="alert" class="shrink-0 text-sm text-destructive">{error}</span>{/if}
		<span class="mx-1 h-5 w-px shrink-0 bg-border" aria-hidden="true"></span>
		<div
			class="flex min-w-0 flex-1 items-center gap-2 overflow-x-auto sm:flex-wrap sm:overflow-visible"
		>
			{@render children()}
		</div>
		<Button size="icon-sm" variant="ghost" aria-label={m.selection_clear()} onclick={onclear}>
			<XIcon />
		</Button>
	</div>
{/if}
