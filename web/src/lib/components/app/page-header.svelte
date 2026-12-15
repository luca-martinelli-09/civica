<script lang="ts">
	import { onMount, type Snippet } from 'svelte';
	import { page } from '$app/state';
	import Crumbs, { type Crumb } from '#lib/components/app/crumbs.svelte';
	import Chip from '#lib/components/app/chip.svelte';
	import SectionTabs from '#lib/components/app/section-tabs.svelte';

	/**
	 * Testata delle pagine: titolo (con il conteggio), descrizione breve e azioni a destra. Nel
	 * back-office è sticky, con le schede della sezione sopra e `toolbar` sotto; scorrendo si compatta.
	 */
	let {
		title,
		count,
		description,
		crumbs,
		current,
		narrow = false,
		toolbar,
		children
	}: {
		title: string;
		count?: number;
		description?: string;
		/** Il percorso fino al genitore; la pagina corrente è `current` o il titolo. */
		crumbs?: Crumb[];
		current?: string;
		/** Il contenuto largo quanto i moduli (920px); la fascia resta a tutta larghezza. */
		narrow?: boolean;
		/** Schede o comandi della pagina che restano in vista con la testata. */
		toolbar?: Snippet;
		children?: Snippet;
	} = $props();

	// la stessa testata nel back-office, nella console e nel portale delle famiglie; nel portale,
	// sul telefono, resta in vista sotto la sua barra in alto (alta 3.5rem)
	const sticky = $derived(
		['/(app)', '/console/(area)', '/portale'].some((r) => page.route.id?.startsWith(r) ?? false)
	);
	const portal = $derived(page.route.id?.startsWith('/portale') ?? false);
	let el = $state<HTMLElement>();
	let stuck = $state(false);

	// compatta quando la pagina è scesa e la testata è in cima, ma solo se resta da scorrere più
	// della sua altezza: accorciandosi la pagina, il browser la riporterebbe su e si riaprirebbe
	function measure() {
		if (!el || !sticky) return;
		// in cima: dove la ferma il suo `top` (0, o sotto la barra del portale sul telefono)
		const atTop =
			scrollY > 0 &&
			el.getBoundingClientRect().top < (parseFloat(getComputedStyle(el).top) || 0) + 1;
		const room = document.documentElement.scrollHeight - innerHeight > el.offsetHeight;
		stuck = atTop && (stuck || room);
	}
	onMount(measure);

	// la sua altezza, per chi resta in vista sotto di lei (le intestazioni del calendario)
	$effect(() => {
		if (!el || !sticky) return;
		const root = document.documentElement.style;
		const observer = new ResizeObserver(() =>
			root.setProperty('--page-header', `${el!.offsetHeight}px`)
		);
		observer.observe(el);
		return () => (observer.disconnect(), root.removeProperty('--page-header'));
	});
</script>

<svelte:window onscroll={measure} />

<!-- a tutta larghezza di #contenuto (margini negativi pari al suo padding) e, se è la prima cosa
	della pagina, con lo stesso spazio sopra anche staccata, come la testata della scheda.
	Niente transizioni: la testata cambia altezza, e animarla sposterebbe la pagina a ogni passo -->
<div
	bind:this={el}
	data-bleed={sticky || undefined}
	class={sticky
		? [
				'sticky z-10 -mx-4 border-b bg-background/95 px-4 backdrop-blur first:-mt-4 sm:-mx-6 sm:px-6 sm:first:-mt-6',
				portal ? 'top-14 md:top-0' : 'top-0',
				stuck ? 'py-2 sm:py-3' : ['pt-4 sm:pt-6', toolbar ? 'pb-2' : 'pb-4']
			]
		: 'contents'}
>
	<div
		class={sticky
			? [
					'flex flex-col',
					stuck ? 'gap-2' : 'gap-4',
					narrow
						? 'mx-auto w-full max-w-230'
						: portal && 'mx-auto w-full max-w-7xl' /* come il contenuto del portale */
				]
			: 'contents'}
	>
		{#if sticky}
			<div class={['empty:hidden', stuck && 'max-sm:hidden']}><SectionTabs /></div>
		{/if}
		{#if crumbs}
			<div class={[!sticky && '-mb-1', stuck && 'max-sm:hidden']}>
				<Crumbs items={crumbs} current={current ?? title} />
			</div>
		{/if}
		<header
			class={['flex flex-wrap items-center justify-between gap-3', stuck && 'max-sm:flex-nowrap']}
		>
			<div class="flex min-w-0 flex-col gap-1">
				<div class="flex min-w-0 items-center gap-3">
					<h1 class={stuck ? 'truncate text-lg font-semibold' : 'type-page'}>{title}</h1>
					{#if count !== undefined}<Chip tone="muted" class="tabular-nums">{count}</Chip>{/if}
				</div>
				{#if description && !stuck}
					<p class="max-w-3xl text-sm text-muted-foreground">{description}</p>
				{/if}
			</div>
			{#if children}
				<!-- sul telefono, staccata, resta una riga sola: le azioni scorrono di lato -->
				<div
					class={[
						'flex flex-wrap items-center gap-2',
						stuck && 'max-sm:min-w-0 max-sm:flex-nowrap max-sm:overflow-x-auto',
						// nel portale, sul telefono, staccata: i pulsanti con l'icona restano solo icona,
						// così il titolo ha spazio (il testo resta per i lettori di schermo)
						stuck &&
							portal &&
							'max-sm:[&_[data-slot=button]:has(svg)]:w-11 max-sm:[&_[data-slot=button]:has(svg)]:gap-0 max-sm:[&_[data-slot=button]:has(svg)]:px-0! max-sm:[&_[data-slot=button]:has(svg)]:text-[0px]'
					]}
				>
					{@render children()}
				</div>
			{/if}
		</header>
		{#if toolbar}
			<div class={stuck ? 'max-sm:hidden' : undefined}>{@render toolbar()}</div>
		{/if}
	</div>
</div>
