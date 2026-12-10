<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { bookingStatus } from '#lib/booking.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Le prenotazioni della persona nel periodo caricato; ognuna porta al suo giorno nell'elenco. */
	let { bookings }: { bookings: Schemas['Booking'][] } = $props();
	const when = (b: Schemas['Booking']) => {
		const t = (iso: string) =>
			new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
		return `${new Date(b.starts_at).toLocaleDateString(getLocale())} · ${t(b.starts_at)}–${t(b.ends_at)}`;
	};
	const day = (iso: string) => new Date(iso).toLocaleDateString('sv');
	const href = (b: Schemas['Booking']) =>
		`${resolve('/(app)/prenotazioni')}?${new URLSearchParams({ dal: day(b.starts_at), al: day(b.starts_at) })}`;
</script>

<Card.Root class="py-0">
	<Card.Header class="pt-4">
		<Card.Title><h2>{m.bookings_title()}</h2></Card.Title>
		<Card.Description>{m.person_bookings_hint()}</Card.Description>
	</Card.Header>
	<Table.Root>
		<Table.Header>
			<Table.Row>
				<Table.Head>{m.person_bookings_when()}</Table.Head>
				<Table.Head>{m.booking_space()}</Table.Head>
				<Table.Head>{m.bookings_filter_status()}</Table.Head>
				<Table.Head class="text-right">{m.fee_amount()}</Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each bookings as b (b.id)}
				<Table.Row>
					<Table.Cell>
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'elenco viene da resolve(), più il giorno -->
						<a class="font-medium underline-offset-4 hover:underline" href={href(b)}>{when(b)}</a>
					</Table.Cell>
					<Table.Cell>{b.space_name}</Table.Cell>
					<Table.Cell>
						<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
							{bookingStatus[b.status]?.() ?? b.status}
						</Badge>
					</Table.Cell>
					<Table.Cell class="text-right tabular-nums">
						{b.amount_cents
							? `${money(b.amount_cents)} · ${b.paid ? m.booking_share_paid() : m.booking_share_due()}`
							: '—'}
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
</Card.Root>
