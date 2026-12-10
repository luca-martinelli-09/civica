<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import OfferForm from '../../offer-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.offers_edit()} · {data.offer.name} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/offerte/[id]', { id: data.offer.id }), label: data.offer.name }}
	title={m.offers_edit()}
/>
<OfferForm offer={data.offer} types={data.types} units={data.units} seasons={data.seasons} />
