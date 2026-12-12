<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DayChoice from '#lib/components/booking/day-choice.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import TicketLines from '#lib/components/booking/ticket-lines.svelte';
	import PayMethod from '#lib/components/booking/pay-method.svelte';
	import { allDay, bookingStatus, payMethods } from '#lib/booking.js';
	import { bookingTotal } from '#lib/booking-total.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import PartyCount from '#lib/components/booking/party-count.svelte';
	import PartyPeople from '#lib/components/booking/party-people.svelte';
	import { attendeesOf, type Companion } from '#lib/booking-people.js';
	import { attendeesFor, type Answers } from '#lib/participation.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Prenotazione degli spazi aperti a tutti, senza accesso: orario, nome ed email; se si paga,
	 * il pagamento online parte subito e la prenotazione resta trattenuta finché non è pagata. Nella
	 * pagina pubblica e nei widget per il sito (dove i link escono dall'iframe). Con uno spazio solo
	 * non si sceglie lo spazio.
	 */
	let { spaces, target }: { spaces: Schemas['BookableSpace'][]; target?: '_blank' } = $props();

	let space = $state('');
	let day = $state('');
	let picked = $state<string | null>(null);
	let count = $state(1);
	let queued = $state(false);
	let method = $state('online');
	let amount = $state<number | null>(null);
	let who = $state({ first: '', last: '', email: '' });
	let answers = $state<Answers>({});
	// la prima persona è chi prenota, finché non se ne cambia il nome (si prenota per altri)
	let lead = $state<{ first: string; last: string; answers: Answers }>({
		first: '',
		last: '',
		answers: {}
	});
	let leadEdited = $state(false);
	$effect(() => {
		const [first, last] = [who.first, who.last];
		if (!leadEdited) [lead.first, lead.last] = [first, last];
	});
	let companions = $state<Companion[]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let made = $state<Schemas['PublicBooking'] | null>(null);
	let checkout = $state<string | null>(null);

	$effect(() => {
		space ||= spaces[0]?.id ?? '';
	});
	const chosen = $derived(spaces.find((s) => s.id === space));
	const manageHref = $derived(
		made ? `${resolve('/prenotazione/[code]', { code: made.code })}?f=${made.signature}` : ''
	);
	let party = $derived(chosen?.party_min ?? 1);
	let tickets = $state<Schemas['TicketLine'][]>([]);
	// il tariffario del turno (fascia, periodo o spazio); prima degli orari quello dello spazio
	let dayPrices = $state<Schemas['PriceChoice'][]>([]);
	const prices = $derived(dayPrices.length ? dayPrices : (chosen?.prices ?? []));
	const free = $derived(bookingTotal(prices, tickets, amount) === 0);
	const when = (b: Schemas['PublicBooking']) =>
		allDay(b.starts_at, b.ends_at)
			? new Date(b.starts_at).toLocaleDateString(getLocale(), {
					weekday: 'long',
					day: 'numeric',
					month: 'long'
				})
			: `${new Date(b.starts_at).toLocaleString(getLocale(), {
					weekday: 'long',
					day: 'numeric',
					month: 'long',
					hour: '2-digit',
					minute: '2-digit'
				})}–${new Date(b.ends_at).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' })}`;

	async function book(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		checkout = null;
		try {
			made = await api<Schemas['PublicBooking']>('/public/bookings', {
				method: 'POST',
				body: {
					space_id: space,
					starts_at: picked!,
					slots: count,
					waitlist: queued,
					payment_method: method,
					party_size: party,
					tickets: prices.length ? tickets.filter((t) => t.quantity > 0) : [],
					first_name: who.first,
					last_name: who.last,
					email: who.email,
					answers: answers as Record<string, never>,
					attendees: chosen ? attendeesFor(chosen.form, attendeesOf(lead, companions, [])) : []
				} satisfies Schemas['PublicBookingInput']
			});
			if (made.status === 'held') {
				const c = await api<Schemas['Checkout']>('/public/booking-payments', {
					method: 'POST',
					body: { code: made.code } satisfies Schemas['BookingPaymentInput']
				});
				checkout = c.checkout_url;
			}
		} catch (err) {
			error =
				err instanceof ApiError
					? [err.message, err.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

{#if made}
	<Alert.Root>
		<Alert.Title>
			{made.status === 'held'
				? m.public_booking_pay_hint()
				: (bookingStatus[made.status]?.() ?? made.status)}
		</Alert.Title>
		<Alert.Description class="flex flex-col gap-1">
			<span class="first-letter:uppercase">{made.space_name} · {when(made)}</span>
			<span>
				{m.public_booking_code()} <span class="font-mono">{made.code}</span>
				{#if made.amount_cents}· {money(made.amount_cents)}{/if}
			</span>
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolve() più la firma -->
			<a href={manageHref} {target} class="underline underline-offset-2"
				>{m.manage_booking_open()}</a
			>
			{#if checkout}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- pagina del provider di pagamento -->
				<Button class="mt-2 self-start" href={checkout} {target}>{m.public_events_pay_now()}</Button
				>
			{/if}
		</Alert.Description>
	</Alert.Root>
{/if}

{#if spaces.length === 0}
	<p class="text-muted-foreground">{m.booking_no_spaces()}</p>
{:else}
	<Card.Root>
		<Card.Content>
			<form class="flex flex-col gap-4" onsubmit={book}>
				<Field.FieldGroup>
					{#if spaces.length > 1}
						<Field.Field>
							<Field.FieldLabel for="pb-space">{m.booking_space()}</Field.FieldLabel>
							<Choice
								id="pb-space"
								items={spaces.map((s) => ({ value: s.id, label: s.name }))}
								bind:value={space}
							/>
						</Field.Field>
					{/if}
					{#if spaces.length === 1 && chosen}
						<h2 class="type-section">{chosen.name}</h2>
					{/if}
					{#if chosen?.description || chosen?.location}
						<p class="text-sm whitespace-pre-line text-muted-foreground">
							{[chosen.description, chosen.location].filter(Boolean).join('\n')}
						</p>
					{/if}
					{#if chosen}
						<div class="@container">
							<div class="grid items-start gap-6 @2xl:grid-cols-[minmax(0,24rem)_1fr]">
								<DayChoice {space} open waitlist={chosen.waitlist ?? false} bind:day />
								{#if day}
									<SlotPicker
										priced={!prices.length}
										bind:prices={dayPrices}
										{space}
										{day}
										{party}
										max={chosen.max_slots ?? 1}
										waitlist={chosen.waitlist ?? false}
										open
										bind:picked
										bind:amount
										bind:count
										bind:queued
									/>
								{/if}
							</div>
						</div>
						{#if prices.length}
							<TicketLines
								id="pb-tickets"
								{prices}
								min={chosen.party_min ?? 1}
								max={chosen.party_max}
								bind:tickets
								bind:party
							/>
						{:else}
							<PartyCount
								id="pb-party"
								min={chosen.party_min ?? 1}
								max={chosen.party_max}
								bind:party
							/>
						{/if}
					{/if}
					<div class="grid gap-4 sm:grid-cols-2">
						<Field.Field>
							<Field.FieldLabel for="pb-first">{m.person_first_name()}</Field.FieldLabel>
							<Input id="pb-first" required autocomplete="given-name" bind:value={who.first} />
						</Field.Field>
						<Field.Field>
							<Field.FieldLabel for="pb-last">{m.person_last_name()}</Field.FieldLabel>
							<Input id="pb-last" required autocomplete="family-name" bind:value={who.last} />
						</Field.Field>
					</div>
					<Field.Field>
						<Field.FieldLabel for="pb-email">{m.events_email()}</Field.FieldLabel>
						<Input
							id="pb-email"
							type="email"
							required
							autocomplete="email"
							bind:value={who.email}
						/>
					</Field.Field>
					{#if chosen}
						<PartyPeople
							id="pb-people"
							form={chosen.form}
							{party}
							editableBooker
							onbookeredit={() => (leadEdited = true)}
							bind:booker={lead}
							bind:companions
							bind:answers
						/>
					{/if}
					{#if !queued && !free}
						<PayMethod
							methods={chosen?.payment_methods ?? ['online']}
							labels={payMethods}
							bind:value={method}
						/>
					{/if}
				</Field.FieldGroup>
				{#if error}<ErrorAlert message={error} />{/if}
				<Button type="submit" class="w-full sm:w-auto sm:self-start" disabled={busy || !picked}>
					{queued
						? m.booking_join_waitlist()
						: method === 'online' && !free
							? m.booking_book()
							: m.bookings_book()}
				</Button>
				{#if method === 'online' && !queued && !free}
					<p class="text-sm text-muted-foreground">{m.booking_hold_hint()}</p>
				{/if}
			</form>
		</Card.Content>
	</Card.Root>
{/if}
