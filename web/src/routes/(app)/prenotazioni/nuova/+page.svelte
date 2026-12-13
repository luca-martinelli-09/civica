<script lang="ts">
	import { today as todayIso } from '#lib/format.js';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import DeskBooking from '../desk-booking.svelte';
	import type { PageProps } from './$types';

	/** Prenotazione allo sportello, su una pagina sua; fatta, si apre la prenotazione. */
	let { data }: PageProps = $props();
	// svelte-ignore state_referenced_locally
	let day = $state(data.day ?? todayIso());
	const list = resolve('/(app)/prenotazioni');
</script>

<svelte:head><title>{m.bookings_new()} · {m.app_name()}</title></svelte:head>

<FormLayout title={m.bookings_new()} crumbs={[{ label: m.bookings_title(), href: list }]}>
	<FormSection title={m.bookings_section_desk()} columns={1}>
		<DeskBooking
			spaces={data.spaces}
			bind:day
			space={data.space}
			at={data.at}
			onbooked={({ id }) =>
				// al posto del modulo: Indietro non riporta al modulo vuoto
				goto(resolve('/(app)/prenotazioni/[id]', { id }), { replaceState: true })}
		/>
	</FormSection>
</FormLayout>
