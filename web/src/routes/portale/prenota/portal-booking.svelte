<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { checkout } from '../rate.js';
	import Choice from '#lib/components/app/choice.svelte';
	import NoticeFold from '#lib/components/app/notice-fold.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import BookingSteps from '#lib/components/booking/booking-steps.svelte';
	import BookingSummary from '#lib/components/booking/booking-summary.svelte';
	import DayChoice from '#lib/components/booking/day-choice.svelte';
	import PartyCount from '#lib/components/booking/party-count.svelte';
	import PartyPeople from '#lib/components/booking/party-people.svelte';
	import PassChoice from '#lib/components/booking/pass-choice.svelte';
	import PayMethod from '#lib/components/booking/pay-method.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import TicketLines from '#lib/components/booking/ticket-lines.svelte';
	import { bookingStatus, bookingWhen, isOnline, payMethods } from '#lib/booking.js';
	import { attendeesOf, participantsOf, type Companion } from '#lib/booking-people.js';
	import {
		clearDraft,
		controlId,
		draftKey,
		guardianAsk,
		issuesOf,
		loadDraft,
		saveDraft,
		type Step
	} from '#lib/booking-steps.js';
	import { bookingTotal } from '#lib/booking-total.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { attendeesFor, type Answers } from '#lib/participation.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { toast } from '#lib/toast.svelte.js';
	import { chosen as selected } from '../family.svelte.js';

	/**
	 * La prenotazione di uno spazio dal portale, a passi: quando, chi partecipa (familiari, ospiti
	 * e, sugli spazi che si prenotano interi, altri soci col numero di tessera), i campi della
	 * prenotazione se lo spazio ne chiede, e il riepilogo con carnet e pagamento. Quanto scelto resta
	 * ricaricando la pagina (`sessionStorage`, finché non si prenota).
	 */
	let {
		space,
		family
	}: {
		space: Schemas['BookableSpace'];
		family: { id: string; first_name: string; last_name: string }[];
	} = $props();

	// svelte-ignore state_referenced_locally
	const key = draftKey([space.id]);
	const empty = {
		day: '',
		picked: null as string | null,
		count: 1,
		queued: false,
		party: 0,
		tickets: [] as Schemas['TicketLine'][],
		method: '',
		pickedWho: '',
		lead: { first: '', last: '', answers: {} as Answers },
		companions: [] as Companion[],
		answers: {} as Answers,
		split: true
	};
	const saved = loadDraft(sessionStorage, key, empty) ?? {};

	let day = $state(saved.day ?? '');
	let picked = $state<string | null>(saved.picked ?? null);
	let endsAt = $state<string | null>(null);
	let count = $state(saved.count ?? 1);
	let queued = $state(saved.queued ?? false);
	let method = $state(saved.method ?? '');
	let amount = $state<number | null>(null);
	// la persona del selettore della famiglia, finché chi prenota non ne sceglie un'altra
	let pickedWho = $state(saved.pickedWho ?? '');
	const who = $derived(
		pickedWho || ((family.find((p) => p.id === selected.id) ?? family[0])?.id ?? '')
	);
	// si parte dal minimo dello spazio; chi prenota lo cambia
	// svelte-ignore state_referenced_locally
	let party = $state(saved.party || (space.party_min ?? 1));
	let tickets = $state<Schemas['TicketLine'][]>(saved.tickets ?? []);
	// il tariffario del turno (fascia, periodo o spazio); prima degli orari quello dello spazio
	let dayPrices = $state<Schemas['PriceChoice'][]>([]);
	const prices = $derived(dayPrices.length ? dayPrices : (space.prices ?? []));
	const totalCents = $derived(bookingTotal(prices, tickets, amount));
	const free = $derived(totalCents === 0);
	const partyMin = $derived(space.party_min ?? 1);
	const partyMax = $derived(space.party_max ?? null);

	// chi partecipa oltre a chi prenota: ospiti, familiari e, sugli spazi che si prenotano interi
	// (campi, sale), altri soci col numero di tessera, che con la quota divisa pagano la loro
	let companions = $state<Companion[]>(saved.companions ?? []);
	let lead = $state(saved.lead ?? empty.lead);
	$effect(() => {
		const p = family.find((x) => x.id === who);
		lead.first = p?.first_name ?? '';
		lead.last = p?.last_name ?? '';
	});
	const members = $derived(space.kind !== 'event' && space.shared_capacity == null);
	const participants = $derived(members ? participantsOf(companions) : []);
	let split = $state(saved.split ?? true);
	// con chi non è della famiglia le quote si dividono solo pagando online: sul posto resterebbe un
	// debito a nome di chi non ha accettato niente
	const outsiders = $derived(participants.some((p) => !family.some((x) => x.id === p.person_id)));
	const offerSplit = $derived(!outsiders || space.payment_methods.some(isOnline));
	const splitting = $derived(split && participants.length > 0 && (!outsiders || isOnline(method)));
	let pass = $state<string | null>(null);
	let answers = $state<Answers>(saved.answers ?? {});
	const people = $derived(Math.max(party, participants.length + 1));
	const orderFields = $derived(space.form.fields.some((f) => (f.scope ?? 'order') === 'order'));

	// per i minori della famiglia che prenota o che partecipano: firma, consensi e dichiarazione
	let needs = $state<Schemas['BookingNeeds'] | null>(null);
	let needsError = $state('');
	$effect(() => {
		api<Schemas['BookingNeeds']>(`/portal/spaces/${space.id}/booking-needs`)
			.then((n) => (needs = n))
			.catch((e) => (needsError = e instanceof ApiError ? e.message : m.error_internal()));
	});
	const ask = $derived(
		guardianAsk(needs, [who, ...participants.flatMap((p) => (p.person_id ? [p.person_id] : []))])
	);
	let given = $state<Record<string, boolean>>({});
	let declaration = $state(false);
	const consentKey = (c: { person: string; notice: string }) => `${c.person}.${c.notice}`;
	const asked = $derived(
		(needs?.notices ?? [])
			.map((n) => ({
				n,
				people: ask.consents.filter((c) => c.notice === n.id).map((c) => c.person)
			}))
			.filter((x) => x.people.length)
	);
	const firstName = (id: string) => family.find((p) => p.id === id)?.first_name ?? '';
	const fullName = (id: string) => {
		const p = family.find((x) => x.id === id);
		return p ? `${p.first_name} ${p.last_name}` : '';
	};
	const guardianFields = $derived(ask.consents.length > 0 || ask.declaration || ask.awaiting);

	// la bozza, finché non si prenota
	let done = false;
	$effect(() => {
		const draft = $state.snapshot({
			day,
			picked,
			count,
			queued,
			party,
			tickets,
			method,
			pickedWho,
			lead,
			companions,
			answers,
			split
		});
		if (!done) saveDraft(sessionStorage, key, draft);
	});

	const steps = $derived<{ key: Step; label: string; skip?: boolean }[]>([
		{ key: 'when', label: m.booking_step_when() },
		{
			key: 'who',
			label: m.booking_people(),
			// niente da dire: una persona sola, fissa, senza nomi né soci né familiari da scegliere
			skip:
				!prices.length &&
				partyMin === partyMax &&
				!space.form.attendees &&
				!members &&
				family.length <= 1
		},
		{ key: 'details', label: m.booking_step_details(), skip: !orderFields && !guardianFields },
		{ key: 'confirm', label: m.booking_step_confirm() }
	]);

	const IDS = { party: 'booking-party', tickets: 'booking-tickets', people: 'booking-people' };
	const range = $derived(
		partyMax != null
			? m.booking_party_range({ min: partyMin, max: partyMax })
			: m.booking_party_at_least({ min: partyMin })
	);
	const say = (code: string) =>
		code === 'pick'
			? m.portal_book_pick_slot()
			: code === 'range'
				? range
				: code === 'guardian'
					? m.error_booking_guardian_required()
					: m.field_required();
	function issues(step: Step) {
		const found = issuesOf(step, {
			picked,
			party,
			partyMin,
			partyMax,
			tickets: prices.length ? tickets : null,
			form: space.form,
			bookerNamed: false,
			booker: lead,
			companions,
			answers,
			contact: null,
			guardian: {
				unsigned: ask.unsigned.length > 0,
				consents: Object.fromEntries(
					ask.consents.map((c) => [consentKey(c), !!given[consentKey(c)]])
				),
				declaration: ask.declaration ? declaration : null
			}
		});
		return Object.fromEntries(
			Object.entries(found).map(([k, code]) => [
				controlId(k, { ...IDS, contact: 'booking' }, companions),
				say(code)
			])
		);
	}
	// gli errori dell'API senza un campo, al passo dove si corregge
	const errorStep = (e: unknown): Step | undefined =>
		e instanceof ApiError
			? (
					{
						space_busy: 'when',
						booking_over_capacity: 'who',
						booking_member_not_found: 'who',
						booking_guardian_required: 'who'
					} as Record<string, Step>
				)[e.code]
			: undefined;

	const totalText = $derived(
		queued
			? m.booking_slot_waitlist()
			: pass
				? m.booking_free()
				: totalCents == null
					? '—'
					: totalCents === 0
						? m.booking_free()
						: prices.length && count > 1
							? m.booking_price_each({ amount: money(totalCents) })
							: money(totalCents)
	);

	async function book() {
		const b = await api<Schemas['Booking']>('/bookings', {
			method: 'POST',
			body: {
				space_id: space.id,
				person_id: who,
				starts_at: picked!,
				slots: count,
				waitlist: queued,
				payment_method: method,
				party_size: people,
				tickets: prices.length ? tickets.filter((t) => t.quantity > 0) : [],
				participants,
				split: splitting && !pass,
				pass_id: pass,
				answers: answers as Record<string, never>,
				attendees: attendeesFor(space.form, attendeesOf(lead, companions, family)),
				consents: ask.consents
					.filter((c) => given[consentKey(c)])
					.map((c) => ({ person_id: c.person, notice_id: c.notice })),
				declaration: ask.declaration && declaration
			} satisfies Schemas['BookingInput']
		});
		done = true;
		clearDraft(sessionStorage, key);
		if (b.status === 'held' && b.installment_id)
			await checkout(
				[b.installment_id],
				method,
				resolve('/portale/prenotazioni/[id]', { id: b.id })
			);
		else {
			await goto(resolve('/portale/prenotazioni/[id]', { id: b.id }), { invalidateAll: true });
			toast(m.booking_done({ status: bookingStatus[b.status]?.() ?? b.status }));
		}
	}
</script>

{#snippet summary(full = false)}
	<BookingSummary
		name={full ? space.name : ''}
		person={full ? fullName(who) : ''}
		when={picked && endsAt ? bookingWhen(picked, endsAt) : ''}
		{day}
		{count}
		party={people}
		{prices}
		{tickets}
	/>
{/snippet}

{#if needsError}<ErrorAlert message={needsError} />{/if}
<BookingSteps
	{steps}
	{issues}
	{errorStep}
	confirm={book}
	confirmLabel={queued
		? m.booking_join_waitlist()
		: isOnline(method) && !free && !pass
			? m.booking_book()
			: m.bookings_book()}
	total={totalText}
	barClass="bottom-[calc(5.75rem+env(safe-area-inset-bottom))] md:bottom-3 md:left-[calc(16rem+0.75rem)]"
	stickyClass="mx-[calc(-1*var(--portal-bleed))] px-(--portal-bleed)"
	{summary}
>
	{#snippet content(step)}
		{#if step === 'when'}
			{#if space.access === 'members'}
				<p class="text-sm text-muted-foreground">{m.events_access_members()}</p>
			{/if}
			<div class="@container">
				<div class="grid items-start gap-6 @2xl:grid-cols-[minmax(0,24rem)_1fr]">
					<DayChoice space={space.id} waitlist={space.waitlist ?? false} bind:day />
					{#if day}
						<SlotPicker
							priced={!prices.length}
							bind:prices={dayPrices}
							space={space.id}
							{day}
							{party}
							max={space.max_slots ?? 1}
							waitlist={space.waitlist ?? false}
							bind:picked
							bind:amount
							bind:count
							bind:queued
							bind:endsAt
						/>
					{/if}
				</div>
			</div>
		{:else if step === 'who'}
			{#if family.length > 1 || !prices.length}
				<div class="grid items-start gap-4 sm:grid-cols-2">
					{#if family.length > 1}
						<Field.Field class="min-w-0">
							<Field.FieldLabel for="booking-who">{m.booking_who()}</Field.FieldLabel>
							<Choice
								id="booking-who"
								items={family.map((p) => ({
									value: p.id,
									label: `${p.first_name} ${p.last_name}`
								}))}
								value={who}
								onchange={(v) => (pickedWho = v)}
							/>
						</Field.Field>
					{/if}
					{#if !prices.length}
						<PartyCount id={IDS.party} min={partyMin} max={partyMax} bind:party />
					{/if}
				</div>
			{/if}
			{#if prices.length}
				<TicketLines
					id={IDS.tickets}
					{prices}
					min={partyMin}
					max={partyMax}
					bind:tickets
					bind:party
				/>
			{/if}
			<PartyPeople
				id={IDS.people}
				part="people"
				form={space.form}
				{party}
				bookerId={who}
				{family}
				{members}
				bind:booker={lead}
				bind:companions
				bind:answers
			/>
			{#if participants.length && !free && offerSplit}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox bind:checked={split} />
					{m.booking_split()}
				</label>
			{/if}
		{:else if step === 'details'}
			<PartyPeople
				id={IDS.people}
				part="order"
				form={space.form}
				{party}
				bookerId={who}
				{family}
				{members}
				bind:booker={lead}
				bind:companions
				bind:answers
			/>
			{#if guardianFields}
				<div class="flex flex-col gap-3">
					<p class="text-sm text-muted-foreground">
						{m.booking_guardian_sign({
							names: ask.minors.map(firstName).join(', ')
						})}
					</p>
					{#if asked.length}
						<div id="booking-consents" class="flex flex-col gap-3">
							{#each asked as { n, people: minors } (n.id)}
								<div class="flex flex-col gap-2 rounded-md border p-3">
									<NoticeFold title={n.title} body={n.body} />
									{#each minors as p (p)}
										{@const k = consentKey({ person: p, notice: n.id })}
										<Field.Field orientation="horizontal">
											<Checkbox
												id="booking-consent-{p}-{n.id}"
												checked={!!given[k]}
												onCheckedChange={(on) => (given[k] = on)}
											/>
											<Field.FieldLabel for="booking-consent-{p}-{n.id}" class="font-normal">
												{m.portal_notice_accept()} · {firstName(p)}
											</Field.FieldLabel>
										</Field.Field>
									{/each}
								</div>
							{/each}
						</div>
					{/if}
					{#if ask.declaration}
						<Field.Field orientation="horizontal">
							<Checkbox id="booking-declaration" bind:checked={declaration} />
							<Field.FieldLabel for="booking-declaration" class="font-normal">
								{m.portal_enroll_declaration()}
							</Field.FieldLabel>
						</Field.Field>
					{/if}
					{#if ask.awaiting}
						<p class="text-sm">{m.booking_guardian_awaiting()}</p>
					{/if}
				</div>
			{/if}
		{:else}
			<!-- il riepilogo completo, anche sul computer dove c'è già quello a lato: qui si controlla
				tutto prima di prenotare -->
			<div class="flex flex-col gap-3 rounded-lg border p-4 text-sm">
				{@render summary(true)}
				<p class="flex items-baseline justify-between gap-3 border-t pt-3 font-semibold">
					<span>{m.booking_total()}</span>
					<span class="tabular-nums">{totalText}</span>
				</p>
			</div>
			<PassChoice person={who} space={space.id} bind:pass />
			{#if queued}
				<p class="text-sm">{m.booking_waitlist_hint()}</p>
			{:else if !free && !pass}
				<PayMethod methods={space.payment_methods} labels={payMethods} bind:value={method} />
				{#if split && participants.length > 0 && !splitting && !free}
					<p class="text-sm text-muted-foreground">{m.booking_split_online_only()}</p>
				{/if}
			{/if}
		{/if}
	{/snippet}
	{#snippet note()}
		{#if isOnline(method) && !queued && !free && !pass}
			<p class="text-sm text-muted-foreground">{m.booking_hold_hint()}</p>
		{/if}
	{/snippet}
</BookingSteps>
