<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { bookingStatus } from '#lib/booking.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import BookingManage from './booking-manage.svelte';
	import type { PageProps } from './$types';

	/** La pagina di una prenotazione: stato, incasso, orario, persone e dati del modulo. */
	let { data }: PageProps = $props();

	const b = $derived(data.booking);
	const day = $derived(new Date(b.starts_at).toLocaleDateString('sv'));
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const when = $derived(
		`${new Date(b.starts_at).toLocaleDateString(getLocale(), { weekday: 'long', day: 'numeric', month: 'long' })} · ${time(b.starts_at)}–${time(b.ends_at)}`
	);
</script>

<svelte:head><title>{b.person_name} · {b.space_name} · {m.app_name()}</title></svelte:head>

<!-- eslint-disable svelte/no-navigation-without-resolve -- i percorsi vengono da resolve(), più la query -->
<PageHeader
	crumbs={[
		{
			label: m.bookings_title(),
			href: `${resolve('/(app)/prenotazioni')}?${new URLSearchParams({ dal: day, al: day })}`
		}
	]}
	title={`${b.person_name} · ${b.space_name}`}
	description={`${when.charAt(0).toUpperCase()}${when.slice(1)}${b.code ? ` · ${b.code}` : ''}`}
>
	<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
		{bookingStatus[b.status]?.() ?? b.status}
	</Badge>
	<Button
		variant="outline"
		href={`${resolve('/(app)/persone/[id]', { id: b.person_id })}?sezione=prenotazioni`}
	>
		{m.booking_open_person()}
	</Button>
</PageHeader>

{#key b.id}
	<BookingManage booking={b} space={data.space} />
{/key}
