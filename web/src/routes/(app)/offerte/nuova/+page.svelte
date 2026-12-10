<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import OfferForm from '../offer-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.offers_new()} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/offerte'), label: m.offers_title() }}
	title={m.offers_new()}
/>
<OfferForm types={data.types} units={data.units} seasons={data.seasons} />
