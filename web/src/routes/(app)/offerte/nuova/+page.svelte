<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import OfferForm from '../offer-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.offers_new()} · {data.site.name}</title></svelte:head>

<OfferForm
	title={m.offers_new()}
	crumbs={[{ label: m.offers_title(), href: resolve('/(app)/offerte') }]}
	types={data.types}
	units={data.units}
	seasons={data.seasons}
/>
