<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DayChoice from '#lib/components/booking/day-choice.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import TicketLines from '#lib/components/booking/ticket-lines.svelte';
	import PayOptions from '#lib/components/app/pay-options.svelte';
	import PayMethod from '#lib/components/booking/pay-method.svelte';
	import BookingSteps from '#lib/components/booking/booking-steps.svelte';
	import BookingSummary from '#lib/components/booking/booking-summary.svelte';
	import { bookingStatus, bookingWhen, isOnline, payMethods } from '#lib/booking.js';
	import {
		clearDraft,
		controlId,
		draftKey,
		issuesOf,
		loadDraft,
		saveDraft,
		STEP_PARAM,
		type Step
	} from '#lib/booking-steps.js';
	import { bookingTotal } from '#lib/booking-total.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import PartyCount from '#lib/components/booking/party-count.svelte';
	import PartyPeople from '#lib/components/booking/party-people.svelte';
	import { attendeesOf, type Companion } from '#lib/booking-people.js';
	import { attendeesFor, emptyForm, type Answers } from '#lib/participation.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Prenotazione degli spazi aperti a tutti, senza accesso, a passi: quando, chi partecipa, i
	 * propri dati e il riepilogo; se si paga, il pagamento online parte subito e la prenotazione
	 * resta trattenuta finché non è pagata. Nella pagina pubblica e nei widget per il sito (dove i
	 * link escono dall'iframe). Con uno spazio solo non si sceglie lo spazio. Quanto scritto resta
	 * ricaricando la pagina (`sessionStorage`, finché non si prenota).
	 */
	let { spaces, target }: { spaces: Schemas['BookableSpace'][]; target?: '_blank' } = $props();

	// svelte-ignore state_referenced_locally
	const key = draftKey(spaces.map((s) => s.id));
	const empty = {
		space: '',
		day: '',
		picked: null as string | null,
		count: 1,
		queued: false,
		party: 0,
		tickets: [] as Schemas['TicketLine'][],
		method: '',
		who: { first: '', last: '', email: '' },
		contactEdited: false,
		lead: { first: '', last: '', answers: {} as Answers },
		companions: [] as Companion[],
		answers: {} as Answers
	};
	const saved = loadDraft(sessionStorage, key, empty) ?? {};

	// svelte-ignore state_referenced_locally
	let space = $state(
		spaces.some((s) => s.id === saved.space) ? saved.space! : (spaces[0]?.id ?? '')
	);
	let day = $state(saved.day ?? '');
	let dayCount = $state<number | null>(null);
	let picked = $state<string | null>(saved.picked ?? null);
	let endsAt = $state<string | null>(null);
	let pickedAllDay = $state(false);
	let count = $state(saved.count ?? 1);
	let queued = $state(saved.queued ?? false);
	let method = $state(saved.method ?? '');
	let amount = $state<number | null>(null);
	let who = $state(saved.who ?? empty.who);
	// la prima persona è chi prenota: i suoi recapiti vengono dal suo nome, finché non si cambiano
	let lead = $state(saved.lead ?? empty.lead);
	let contactEdited = $state(saved.contactEdited ?? false);
	$effect(() => {
		const [first, last] = [lead.first, lead.last];
		if (!contactEdited) [who.first, who.last] = [first, last];
	});
	let answers = $state<Answers>(saved.answers ?? {});
	let companions = $state<Companion[]>(saved.companions ?? []);
	let made = $state<Schemas['PublicBooking'] | null>(null);
	let checkout = $state<string | null>(null);
	let howTo = $state<Schemas['PaymentOptions'] | null>(null);

	$effect(() => {
		space ||= spaces[0]?.id ?? '';
	});
	const chosen = $derived(spaces.find((s) => s.id === space));
	const form = $derived(chosen?.form ?? emptyForm());
	const partyMin = $derived(chosen?.party_min ?? 1);
	const partyMax = $derived(chosen?.party_max ?? null);
	let party = $derived(chosen?.party_min ?? 1);
	if (saved.party) party = saved.party;
	let tickets = $state<Schemas['TicketLine'][]>(saved.tickets ?? []);
	// il tariffario del turno (fascia, periodo o spazio); prima degli orari quello dello spazio
	let dayPrices = $state<Schemas['PriceChoice'][]>([]);
	const prices = $derived(dayPrices.length ? dayPrices : (chosen?.prices ?? []));
	const totalCents = $derived(bookingTotal(prices, tickets, amount));
	const free = $derived(totalCents === 0);

	// la bozza, finché non si prenota
	$effect(() => {
		if (made) return;
		saveDraft(
			sessionStorage,
			key,
			$state.snapshot({
				space,
				day,
				picked,
				count,
				queued,
				party,
				tickets,
				method,
				who,
				contactEdited,
				lead,
				companions,
				answers
			})
		);
	});

	const steps = $derived<{ key: Step; label: string; skip?: boolean }[]>([
		{
			key: 'when',
			label: m.booking_step_when(),
			// una data sola, tutto il giorno e già presa: non c'è niente da scegliere
			skip: spaces.length === 1 && dayCount === 1 && pickedAllDay && !!picked
		},
		{
			key: 'who',
			label: m.booking_people(),
			skip: !prices.length && partyMin === partyMax && !form.attendees
		},
		{ key: 'details', label: m.booking_step_contact() },
		{ key: 'confirm', label: m.booking_step_confirm() }
	]);

	const IDS = { party: 'pb-party', tickets: 'pb-tickets', people: 'pb-people', contact: 'pb' };
	const range = $derived(
		partyMax != null
			? m.booking_party_range({ min: partyMin, max: partyMax })
			: m.booking_party_at_least({ min: partyMin })
	);
	const say = (code: string) =>
		code === 'pick'
			? m.portal_book_pick_slot()
			: code === 'email'
				? m.error_person_email_invalid()
				: code === 'range'
					? range
					: m.field_required();
	function issues(step: Step) {
		const found = issuesOf(step, {
			picked,
			party,
			partyMin,
			partyMax,
			tickets: prices.length ? tickets : null,
			form,
			bookerNamed: true,
			booker: lead,
			companions,
			answers,
			contact: who
		});
		return Object.fromEntries(
			Object.entries(found).map(([k, code]) => [controlId(k, IDS, companions), say(code)])
		);
	}
	// gli errori dell'API senza un campo, al passo dove si corregge
	const errorStep = (e: unknown): Step | undefined =>
		e instanceof ApiError
			? ({ space_busy: 'when', booking_over_capacity: 'who' } as Record<string, Step>)[e.code]
			: undefined;

	const totalText = $derived(
		queued
			? m.booking_slot_waitlist()
			: totalCents == null
				? '—'
				: totalCents === 0
					? m.booking_free()
					: prices.length && count > 1
						? m.booking_price_each({ amount: money(totalCents) })
						: money(totalCents)
	);
	const people = $derived(
		form.attendees
			? attendeesOf(lead, companions, [])
					.map((a) => `${a.first_name} ${a.last_name}`.trim())
					.filter(Boolean)
			: []
	);

	async function book() {
		checkout = null;
		const b = await api<Schemas['PublicBooking']>('/public/bookings', {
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
				attendees: attendeesFor(form, attendeesOf(lead, companions, []))
			} satisfies Schemas['PublicBookingInput']
		});
		clearDraft(sessionStorage, key);
		if (b.status === 'held') {
			// la prenotazione c'è già: se il pagamento non parte si paga dal link per gestirla
			const c = await api<Schemas['Checkout']>('/public/booking-payments', {
				method: 'POST',
				body: { code: b.code, method } satisfies Schemas['BookingPaymentInput']
			}).catch(() => null);
			checkout = c?.checkout_url ?? null;
		} else if (method === 'bank_transfer' && b.amount_cents) {
			// i dati del bonifico; se non arrivano restano nel link per gestirla
			const q = new URLSearchParams({ f: b.signature });
			howTo = await api<Schemas['ManagedBooking']>(
				`/public/bookings/${encodeURIComponent(b.code)}?${q}`
			)
				.then((x) => x.payment ?? null)
				.catch(() => null);
		}
		made = b;
	}

	const manageHref = $derived(
		made ? `${resolve('/prenotazione/[code]', { code: made.code })}?f=${made.signature}` : ''
	);
	// di nuovo da capo, nella stessa pagina (anche nel widget)
	const again = $derived.by(() => {
		const url = new URL(page.url.href);
		url.searchParams.delete(STEP_PARAM);
		return `${url.pathname}${url.search}`;
	});
	let doneHeading = $state<HTMLElement>();
	$effect(() => {
		if (made) doneHeading?.focus();
	});
</script>

{#snippet summary()}
	{#if chosen}
		<BookingSummary
			name={spaces.length > 1 ? chosen.name : ''}
			when={picked && endsAt ? bookingWhen(picked, endsAt) : ''}
			{day}
			{count}
			{party}
			{prices}
			{tickets}
		/>
	{/if}
{/snippet}

{#if made}
	<Alert.Root>
		<Alert.Title>
			<span bind:this={doneHeading} tabindex="-1" class="outline-none">
				{made.status === 'held'
					? m.public_booking_pay_hint()
					: (bookingStatus[made.status]?.() ?? made.status)}
			</span>
		</Alert.Title>
		<Alert.Description class="flex flex-col gap-1">
			<span class="first-letter:uppercase">
				{made.space_name} · {bookingWhen(made.starts_at, made.ends_at)}
			</span>
			<span>
				{m.public_booking_code()} <span class="font-mono">{made.code}</span>
				{#if made.amount_cents}· {money(made.amount_cents)}{/if}
			</span>
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolve() più la firma -->
			<a href={manageHref} {target} class="underline underline-offset-2"
				>{m.manage_booking_open()}</a
			>
			<span class="mt-2 flex flex-wrap gap-2">
				{#if checkout}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- pagina del provider di pagamento -->
					<Button href={checkout} {target}>{m.public_events_pay_now()}</Button>
				{/if}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- la pagina stessa, senza il passo -->
				<Button variant="outline" href={again} data-sveltekit-reload>{m.booking_again()}</Button>
			</span>
		</Alert.Description>
	</Alert.Root>
	{#if howTo}<PayOptions options={{ ...howTo, methods: ['bank_transfer'] }} />{/if}
{:else if spaces.length === 0}
	<p class="text-muted-foreground">{m.booking_no_spaces()}</p>
{:else if chosen}
	{#if spaces.length === 1}
		<div class="flex flex-col gap-1">
			<h2 class="type-section">{chosen.name}</h2>
			{#if chosen.description || chosen.location}
				<p class="text-sm whitespace-pre-line text-muted-foreground">
					{[chosen.description, chosen.location].filter(Boolean).join('\n')}
				</p>
			{/if}
		</div>
	{/if}
	<BookingSteps
		{steps}
		{issues}
		{errorStep}
		confirm={book}
		confirmLabel={queued
			? m.booking_join_waitlist()
			: isOnline(method) && !free
				? m.booking_book()
				: m.bookings_book()}
		total={totalText}
		level={spaces.length === 1 ? 3 : 2}
		{summary}
	>
		{#snippet content(step)}
			{#if step === 'when'}
				{#if spaces.length > 1}
					<Field.Field>
						<Field.FieldLabel for="pb-space">{m.booking_space()}</Field.FieldLabel>
						<Choice
							id="pb-space"
							items={spaces.map((s) => ({ value: s.id, label: s.name }))}
							bind:value={space}
						/>
						{#if chosen.description || chosen.location}
							<Field.FieldDescription class="whitespace-pre-line">
								{[chosen.description, chosen.location].filter(Boolean).join('\n')}
							</Field.FieldDescription>
						{/if}
					</Field.Field>
				{/if}
				<div class="@container">
					<div class="grid items-start gap-6 @2xl:grid-cols-[minmax(0,24rem)_1fr]">
						<DayChoice
							{space}
							open
							waitlist={chosen.waitlist ?? false}
							bind:day
							bind:count={dayCount}
						/>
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
								bind:allDay={pickedAllDay}
								bind:endsAt
							/>
						{/if}
					</div>
				</div>
			{:else if step === 'who'}
				{#if prices.length}
					<TicketLines
						id={IDS.tickets}
						{prices}
						min={partyMin}
						max={partyMax}
						bind:tickets
						bind:party
					/>
				{:else}
					<PartyCount id={IDS.party} min={partyMin} max={partyMax} bind:party />
				{/if}
				<PartyPeople
					id={IDS.people}
					part="people"
					{form}
					{party}
					editableBooker
					bind:booker={lead}
					bind:companions
					bind:answers
				/>
			{:else if step === 'details'}
				<div class="grid gap-4 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="pb-first-name">{m.person_first_name()}</Field.FieldLabel>
						<Input
							id="pb-first-name"
							required
							autocomplete="given-name"
							bind:value={who.first}
							oninput={() => (contactEdited = true)}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="pb-last-name">{m.person_last_name()}</Field.FieldLabel>
						<Input
							id="pb-last-name"
							required
							autocomplete="family-name"
							bind:value={who.last}
							oninput={() => (contactEdited = true)}
						/>
					</Field.Field>
				</div>
				<Field.Field>
					<Field.FieldLabel for="pb-email">{m.events_email()}</Field.FieldLabel>
					<Input id="pb-email" type="email" required autocomplete="email" bind:value={who.email} />
				</Field.Field>
				<PartyPeople
					id={IDS.people}
					part="order"
					{form}
					{party}
					bind:booker={lead}
					bind:companions
					bind:answers
				/>
			{:else}
				<div class="flex flex-col gap-3 rounded-lg border p-4 text-sm lg:hidden">
					{@render summary()}
					<p class="flex items-baseline justify-between gap-3 border-t pt-3 font-semibold">
						<span>{m.booking_total()}</span>
						<span class="tabular-nums">{totalText}</span>
					</p>
				</div>
				<dl class="grid gap-x-4 gap-y-2 text-sm sm:grid-cols-[auto_1fr]">
					<dt class="text-muted-foreground">{m.booking_summary_contact()}</dt>
					<dd>
						{[`${who.first} ${who.last}`.trim(), who.email.trim()].filter(Boolean).join(' · ')}
					</dd>
					{#if people.length > 1}
						<dt class="text-muted-foreground">{m.booking_people()}</dt>
						<dd>{people.join(', ')}</dd>
					{/if}
				</dl>
				{#if queued}
					<p class="text-sm">{m.booking_waitlist_hint()}</p>
				{:else if !free}
					<PayMethod methods={chosen.payment_methods} labels={payMethods} bind:value={method} />
				{/if}
			{/if}
		{/snippet}
		{#snippet note()}
			{#if isOnline(method) && !queued && !free}
				<p class="text-sm text-muted-foreground">{m.booking_hold_hint()}</p>
			{/if}
		{/snippet}
	</BookingSteps>
{/if}
