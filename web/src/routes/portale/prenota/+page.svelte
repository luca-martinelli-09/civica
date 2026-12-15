<script lang="ts">
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FamilySwitch from '../family-switch.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { spaceKinds } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import PortalBooking from './portal-booking.svelte';
	import type { PageProps } from './$types';

	/** La prenotazione di uno spazio dal portale, a passi (`?spazio=`). */
	let { data }: PageProps = $props();
	const chosen = $derived(data.spaces[0]);
	const back = resolve('/portale/attivita');
</script>

<svelte:head><title>{chosen?.name ?? m.booking_title()} · {data.site.name}</title></svelte:head>

{#if chosen}
	<PageHeader
		title={chosen.name}
		description={[spaceKinds[chosen.kind]?.(), chosen.location].filter(Boolean).join(' · ')}
		crumbs={[{ label: m.portal_nav_catalog(), href: back }]}
	>
		{#snippet toolbar()}<FamilySwitch family={data.family} />{/snippet}
	</PageHeader>
	{#if chosen.description}
		<p class="text-sm whitespace-pre-line">{chosen.description}</p>
	{/if}
	{#key chosen.id}
		<PortalBooking space={chosen} family={data.family} />
	{/key}
{:else}
	<PageHeader title={m.booking_title()} crumbs={[{ label: m.portal_nav_catalog(), href: back }]} />
	<EmptyState title={m.booking_no_spaces()}>
		{#snippet action()}
			<Button variant="outline" href={back}>{m.portal_nav_catalog()}</Button>
		{/snippet}
	</EmptyState>
{/if}
