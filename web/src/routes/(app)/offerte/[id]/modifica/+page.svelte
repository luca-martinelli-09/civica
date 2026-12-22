<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import OfferForm from '../../offer-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.offers_edit()} · {data.offer.name} · {data.site.name}</title></svelte:head>

<OfferForm
	title={m.offers_edit()}
	crumbs={[
		{ label: m.offers_title(), href: resolve('/(app)/offerte') },
		{ label: data.offer.name, href: resolve('/(app)/offerte/[id]', { id: data.offer.id }) }
	]}
	current={m.edit()}
	offer={data.offer}
	types={data.types}
	units={data.units}
	seasons={data.seasons}
/>
