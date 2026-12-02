<script lang="ts">
	import PublicBooking from '#lib/components/booking/public-booking.svelte';
	import OfferList from '#lib/components/widgets/offer-list.svelte';
	import { fitParent, widgetFonts, widgetRadius } from '#lib/widget.js';
	import type { PageProps } from './$types';

	/** Un widget configurato: attività o prenotazione di spazi ed eventi, coi suoi colori. */
	let { data }: PageProps = $props();

	let main = $state<HTMLElement>();
	$effect(() => fitParent(main));
	// i colori del widget al posto di quelli dell'app, in tutta la pagina dell'iframe
	$effect(() => {
		const { style, text_on_primary } = data.widget;
		const root = document.documentElement.style;
		root.setProperty('--primary', style.primary);
		root.setProperty('--primary-foreground', text_on_primary);
		root.setProperty('--ring', style.primary);
		root.setProperty('--background', style.background);
		root.setProperty('--radius', widgetRadius[style.radius] ?? '0.75rem');
		document.body.style.background = style.background;
	});
</script>

<svelte:head><title>{data.widget.name} · {data.site.name}</title></svelte:head>

<main
	bind:this={main}
	class="flex flex-col gap-4 bg-background p-3"
	style:font-family={widgetFonts[data.widget.style.font]}
>
	{#if data.widget.style.title}
		<h1 class="text-xl font-[650] tracking-[-0.02em]">{data.widget.name}</h1>
	{/if}
	{#if data.spaces}
		<PublicBooking spaces={data.spaces} target="_blank" />
	{:else if data.offers}
		<OfferList offers={data.offers} />
	{/if}
</main>
