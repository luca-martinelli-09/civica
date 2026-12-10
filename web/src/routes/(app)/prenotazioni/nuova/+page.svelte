<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import DeskBooking from '../desk-booking.svelte';
	import type { PageProps } from './$types';

	/** Prenotazione allo sportello, su una pagina sua; fatta, si torna all'elenco del giorno. */
	let { data }: PageProps = $props();
	// svelte-ignore state_referenced_locally
	let day = $state(data.day ?? new Date().toLocaleDateString('sv'));
	const list = resolve('/(app)/prenotazioni');
</script>

<svelte:head><title>{m.bookings_new()} · {m.app_name()}</title></svelte:head>

<PageHeader back={{ href: list, label: m.bookings_title() }} title={m.bookings_new()} />

<Card.Root>
	<Card.Content class="flex flex-col gap-4">
		<DeskBooking
			spaces={data.spaces}
			bind:day
			onbooked={() =>
				// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'elenco viene da resolve()
				goto(`${list}?${new URLSearchParams({ dal: day, al: day })}`)}
		/>
	</Card.Content>
</Card.Root>
