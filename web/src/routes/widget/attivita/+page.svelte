<script lang="ts">
	import OfferList from '#lib/components/widgets/offer-list.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { fitParent } from '#lib/widget.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let main = $state<HTMLElement>();
	$effect(() => fitParent(main));
</script>

<svelte:head><title>{m.public_offers_title()} · {data.site.name}</title></svelte:head>

<main bind:this={main} class="flex flex-col gap-3 p-3">
	<OfferList offers={data.offers} />
</main>
