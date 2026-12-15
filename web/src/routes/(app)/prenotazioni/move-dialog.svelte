<script lang="ts" module>
	/** Dove va la prenotazione trascinata nel calendario. */
	export type MoveTarget = { space_id: string; starts_at: string; ends_at: string; slots: number };
</script>

<script lang="ts">
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import { allDay } from '#lib/booking.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { time, weekdayDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Spostare una prenotazione: dal calendario arriva col posto d'arrivo (`target`) e chiede solo
	 * conferma; dal menu «Sposta» (tastiera, telefono) si scelgono spazio, giorno e turni. Mostra
	 * prima → dopo e chiede se avvisare chi ha prenotato. Se cambiano il prezzo, le quote divise o
	 * gli ingressi del carnet il server lo dice (`booking.price_change`) e si conferma; tutti i
	 * controlli li rifà il server. Si sposta anche una prenotazione passata, o verso il passato, per
	 * correggere i dati: allora lo dice e non avvisa chi ha prenotato, se non lo si chiede.
	 */
	let {
		booking,
		target = null,
		spaces,
		onclose
	}: {
		/** La prenotazione da spostare; `null` = finestra chiusa. */
		booking: Schemas['Booking'] | null;
		target?: MoveTarget | null;
		spaces: Schemas['BookableSpace'][];
		onclose: () => void;
	} = $props();

	let space = $state('');
	let day = $state('');
	let picked = $state<string | null>(null);
	let count = $state(1);
	let endsAt = $state<string | null>(null);
	let notify = $state(true);
	/** Cosa cambia spostandola, dal dettaglio di `booking.price_change` (in JSON). */
	type Effect = {
		before: number;
		after: number;
		shares: { name: string; before: number; after: number; paid: boolean }[];
		pass: { name: string; counted: boolean; before: number; after: number } | null;
	};
	let price = $state<Effect | null>(null);

	// a ogni apertura si riparte dalla prenotazione
	$effect(() => {
		if (!booking) return;
		space = booking.space_id;
		day = new Date(booking.starts_at).toLocaleDateString('sv');
		picked = null;
		count = 1;
	});

	const after = $derived<MoveTarget | null>(
		target ??
			(picked && endsAt
				? { space_id: space, starts_at: picked, ends_at: endsAt, slots: count }
				: null)
	);
	const now = new Date();
	const past = $derived(
		!!booking &&
			(new Date(booking.starts_at) <= now || (!!after && new Date(after.starts_at) <= now))
	);
	// una correzione del passato non si annuncia per email, se non lo si chiede
	$effect(() => {
		void booking;
		notify = !past;
	});
	// un altro posto d'arrivo ha il suo prezzo: si richiede al server
	$effect(() => {
		void [after?.space_id, after?.starts_at, after?.slots];
		price = null;
	});

	const nameOf = (id: string) =>
		spaces.find((s) => s.id === id)?.name ?? (id === booking?.space_id ? booking.space_name : '');
	const describe = (p: { space_id: string; starts_at: string; ends_at: string }) =>
		[
			nameOf(p.space_id),
			weekdayDate(p.starts_at),
			allDay(p.starts_at, p.ends_at)
				? m.booking_all_day()
				: `${time(p.starts_at)}–${time(p.ends_at)}`
		].join(' · ');
	const signed = (cents: number) => `${cents > 0 ? '+' : '−'}${money(Math.abs(cents))}`;

	async function submit() {
		if (!booking || !after) throw new UserError(m.booking_move_pick());
		try {
			await api(`/bookings/${booking.id}`, {
				method: 'PUT',
				body: {
					starts_at: after.starts_at,
					slots: after.slots,
					space_id: after.space_id,
					party_size: booking.party_size,
					answers: booking.answers,
					attendees: booking.attendees,
					notify,
					confirm_price: price !== null
				} satisfies Schemas['BookingChange']
			});
		} catch (e) {
			if (e instanceof ApiError && e.code === 'booking.price_change' && e.detail) {
				price = JSON.parse(e.detail) as Effect;
				throw new UserError(
					price.before === price.after ? m.booking_move_pass_ask() : m.booking_move_price_ask()
				);
			}
			throw e;
		}
		onclose();
	}
</script>

<FormDialog
	bind:open={() => booking !== null, (o) => !o && onclose()}
	title={m.booking_move_title()}
	description={target ? undefined : m.booking_move_hint()}
	submitLabel={price
		? price.before === price.after
			? m.booking_move_confirm_change()
			: m.booking_move_confirm_price()
		: m.booking_move()}
	onsubmit={submit}
>
	{#if booking}
		{#if !target}
			<Field.FieldGroup>
				<div class="grid gap-4 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="mv-space">{m.booking_space()}</Field.FieldLabel>
						<Choice
							id="mv-space"
							items={spaces.map((s) => ({ value: s.id, label: s.name }))}
							bind:value={space}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="mv-day">{m.booking_day()}</Field.FieldLabel>
						<DatePicker id="mv-day" bind:value={day} required />
					</Field.Field>
				</div>
				{#if space && day}
					<SlotPicker
						{space}
						{day}
						endpoint={`/spaces/${space}/slots?past=true`}
						party={booking.party_size}
						max={spaces.find((s) => s.id === space)?.max_slots ?? 1}
						bind:picked
						bind:count
						bind:endsAt
					/>
				{/if}
			</Field.FieldGroup>
		{/if}
		<dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sm">
			<dt class="text-muted-foreground">{m.booking_move_before()}</dt>
			<dd class="first-letter:uppercase">{describe(booking)}</dd>
			<dt class="text-muted-foreground">{m.booking_move_after()}</dt>
			<dd class="font-medium first-letter:uppercase">
				{after ? describe(after) : '—'}
			</dd>
		</dl>
		{#if past}
			<div
				class="flex flex-col gap-1 rounded-md border border-amber-500/50 bg-amber-50 p-3 text-sm dark:bg-amber-950/30"
				role="status"
			>
				<p class="font-medium">{m.booking_move_past_warning()}</p>
				{#if booking.checked_in_at}<p>{m.booking_move_checked_in()}</p>{/if}
			</div>
		{/if}
		{#if price}
			<div
				class="flex flex-col gap-1 rounded-md border border-amber-500/50 bg-amber-50 p-3 text-sm dark:bg-amber-950/30"
			>
				{#if price.before !== price.after}
					<p>
						{m.booking_move_price({
							before: money(price.before),
							after: money(price.after),
							diff: signed(price.after - price.before)
						})}
						{#if !price.shares.length && booking.amount_cents > 0 && (booking.paid || booking.amount_cents > booking.due_cents)}
							{m.booking_move_price_paid()}
						{/if}
					</p>
				{/if}
				{#if price.shares.length}
					<p>{m.booking_move_shares()}</p>
					<ul class="list-disc ps-5">
						{#each price.shares as s, i (i)}
							<li>
								{m.booking_move_share({
									name: s.name,
									before: money(s.before),
									after: money(s.after)
								})}{#if s.paid && s.before > 0}{` (${m.booking_move_share_paid()})`}{/if}
							</li>
						{/each}
					</ul>
				{/if}
				{#if price.pass}
					<p>
						{m.booking_move_pass({
							name: price.pass.name,
							before: price.pass.before,
							after: price.pass.after
						})}
					</p>
				{/if}
			</div>
		{/if}
		<label class="flex min-h-11 items-center gap-3 text-sm">
			<Checkbox bind:checked={notify} />
			{m.booking_move_notify()}
		</label>
	{/if}
</FormDialog>
