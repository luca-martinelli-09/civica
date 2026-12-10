<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fly } from 'svelte/transition';
	import XIcon from '@lucide/svelte/icons/x';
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
		children
	}: {
		count: number;
		/** Il conteggio da mostrare, es. «Soci selezionati: 2». */
		label: string;
		onclear: () => void;
		children: Snippet;
	} = $props();

	const sidebar = useSidebar();

	// finché la barra è aperta, il focus da tastiera non finisce sotto di lei
	$effect(() => {
		if (count === 0) return;
		const root = document.documentElement;
		root.style.scrollPaddingBottom = '6rem';
		return () => root.style.removeProperty('scroll-padding-bottom');
	});
</script>

<!-- sempre presente, perché i lettori di schermo annuncino il conteggio quando cambia -->
<span class="sr-only" aria-live="polite">{count > 0 ? label : ''}</span>

{#if count > 0}
	<!-- lo spazio in fondo perché la barra non copra le ultime righe -->
	<div class="h-16 shrink-0" aria-hidden="true"></div>
	<div
		role="toolbar"
		aria-label={label}
		transition:fly={{ y: 16, duration: 150 }}
		class={cn(
			'fixed bottom-6 left-1/2 z-40 flex max-w-[calc(100vw-2rem)] -translate-x-1/2 flex-wrap items-center gap-2 rounded-xl border bg-popover py-2 pr-2 pl-4 text-popover-foreground shadow-lg',
			sidebar.open && 'md:left-[calc(50%+var(--sidebar-width)/2)]'
		)}
	>
		<span class="text-sm font-medium tabular-nums">{label}</span>
		<span class="mx-1 h-5 w-px bg-border" aria-hidden="true"></span>
		{@render children()}
		<Button size="icon-sm" variant="ghost" aria-label={m.selection_clear()} onclick={onclear}>
			<XIcon />
		</Button>
	</div>
{/if}
