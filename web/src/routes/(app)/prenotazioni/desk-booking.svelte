<script lang="ts">
	import { today as todayIso } from '#lib/format.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import { reload } from '#lib/reload.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import PassChoice from '#lib/components/booking/pass-choice.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import TicketLines from '#lib/components/booking/ticket-lines.svelte';
	import PayMethod from '#lib/components/booking/pay-method.svelte';
	import { deskMethods } from '#lib/booking.js';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import FormActions from '#lib/components/app/form-actions.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import FormFill from '#lib/components/participation/form-fill.svelte';
	import { attendeesFor, type Answers, type AttendeeInput } from '#lib/participation.js';

	/** Prenotazione allo sportello: spazio, giorno, tariffe o persone, orario, chi prenota, gli altri
	 * partecipanti e la quota divisa, il modulo. */
	let {
		spaces,
		day = $bindable(todayIso()),
		space: first = '',
		at = null,
		cancelHref,
		onbooked
	}: {
		spaces: Schemas['BookableSpace'][];
		day?: string;
		/** Lo spazio e l'inizio del turno già scelti (dal calendario). */
		space?: string;
		at?: string | null;
		cancelHref?: string;
		onbooked?: (booking: Schemas['Booking']) => void;
	} = $props();

	// svelte-ignore state_referenced_locally
	let space = $state(first);
	$effect(() => {
		space ||= spaces[0]?.id ?? '';
	});
	const chosen = $derived(spaces.find((s) => s.id === space));
	let party = $derived(chosen?.party_min ?? 1);
	let tickets = $state<Schemas['TicketLine'][]>([]);
	// il tariffario del turno (fascia, periodo o spazio); prima degli orari quello dello spazio
	let dayPrices = $state<Schemas['PriceChoice'][]>([]);
	const prices = $derived(dayPrices.length ? dayPrices : (chosen?.prices ?? []));
	// svelte-ignore state_referenced_locally
	let picked = $state<string | null>(at);
	let count = $state(1);
	let queued = $state(false);
	let method = $state('online');
	let booker = $state<Schemas['PersonRow'] | null>(null);
	let mate = $state<Schemas['PersonRow'] | null>(null);
	let mates = $state<Schemas['PersonRow'][]>([]);
	let split = $state(false);
	let pass = $state<string | null>(null);
	let answers = $state<Answers>({});
	let attendees = $state<AttendeeInput[]>([]);
	const people = $derived(Math.max(party, mates.length + 1));
	let error = $state<string | null>(null);
	let busy = $state(false);
	$effect(() => {
		if (mate) {
			if (!mates.some((x) => x.id === mate!.id)) mates.push(mate);
			mate = null;
		}
	});

	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	async function book(e: SubmitEvent) {
		e.preventDefault();
		error = !picked ? m.portal_book_pick_slot() : !booker ? m.family_pick_person() : null;
		if (error) return;
		busy = true;
		try {
			const booking = await api<Schemas['Booking']>('/bookings', {
				method: 'POST',
				body: {
					space_id: space,
					person_id: booker!.id,
					starts_at: picked!,
					slots: count,
					waitlist: queued,
					payment_method: method,
					party_size: people,
					tickets: prices.length ? tickets.filter((t) => t.quantity > 0) : [],
					participants: mates.map((x) => ({ person_id: x.id })),
					split: split && mates.length > 0 && !pass,
					pass_id: pass,
					answers: answers as Record<string, never>,
					attendees: chosen ? attendeesFor(chosen.form, attendees) : []
				} satisfies Schemas['BookingInput']
			});
			mates = [];
			answers = {};
			attendees = [];
			booker = null;
			picked = null;
			await reload();
			onbooked?.(booking);
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
		}
	}
</script>

{#if spaces.length === 0}
	<EmptyState title={m.booking_no_spaces()} />
{:else}
	<form class="flex flex-col gap-6" onsubmit={book}>
		<FormSection title={m.bookings_section_desk()} columns={1}>
			<Field.FieldGroup>
				<div class="grid gap-4 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="desk-space">{m.booking_space()}</Field.FieldLabel>
						<Choice
							id="desk-space"
							items={spaces.map((s) => ({ value: s.id, label: s.name }))}
							bind:value={space}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="desk-day">{m.booking_day()}</Field.FieldLabel>
						<DatePicker id="desk-day" bind:value={day} />
					</Field.Field>
					{#if !prices.length}
						<Field.Field>
							<Field.FieldLabel for="desk-party">{m.booking_party()}</Field.FieldLabel>
							<NumberField
								id="desk-party"
								min={chosen?.party_min ?? 1}
								max={chosen?.party_max}
								bind:value={party}
							/>
						</Field.Field>
					{/if}
				</div>
				{#if chosen && prices.length}
					<TicketLines
						id="desk-tickets"
						{prices}
						min={chosen.party_min ?? 1}
						max={chosen.party_max}
						bind:tickets
						bind:party
					/>
				{/if}
				<SlotPicker
					priced={!prices.length}
					bind:prices={dayPrices}
					{space}
					{day}
					{party}
					max={chosen?.max_slots ?? 1}
					waitlist
					bind:picked
					bind:count
					bind:queued
				/>
				{#if !queued}
					<PayMethod methods={['online', 'on_site']} labels={deskMethods} bind:value={method} />
				{/if}
				<PersonPicker id="desk-booker" label={m.bookings_booker()} bind:person={booker} />
				<PassChoice person={booker?.id ?? ''} {space} bind:pass />
				<PersonPicker id="desk-mate" label={m.booking_mates()} bind:person={mate} />
				{#if mates.length}
					<ul class="flex flex-col gap-1 text-sm">
						{#each mates as x, i (x.id)}
							<li class="flex items-center gap-2">
								<span class="flex-1">{x.first_name} {x.last_name}</span>
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.booking_mate_remove()}
									onclick={() => mates.splice(i, 1)}
								>
									<XIcon />
								</Button>
							</li>
						{/each}
					</ul>
					<label class="flex min-h-11 items-center gap-3 text-sm">
						<Checkbox bind:checked={split} />
						{m.booking_split()}
					</label>
				{/if}
				{#if chosen}
					<FormFill id="desk-form" form={chosen.form} count={people} bind:answers bind:attendees />
				{/if}
			</Field.FieldGroup>
		</FormSection>
		{#if error}<ErrorAlert message={error} />{/if}
		<FormActions
			pending={busy}
			{cancelHref}
			submitLabel={queued ? m.booking_join_waitlist() : m.bookings_book()}
		/>
	</form>
{/if}
