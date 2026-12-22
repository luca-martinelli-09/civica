<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { reload } from '#lib/reload.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DayChoice from '#lib/components/booking/day-choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PayDialog from '#lib/components/app/pay-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { bookingOpen, bookingWhen, isOnline } from '#lib/booking.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Le azioni di chi ha prenotato, col link firmato (`/public/bookings/{code}/…?f=`): le regole
	 * (fino a quando si annulla o si cambia data), prendere il posto dalla lista d'attesa, pagare,
	 * cambiare data e annullare, con la conferma che dice cosa succede. La usano la pagina del link
	 * dell'email e il dettaglio nel portale; dopo ogni azione la pagina ricarica i suoi dati.
	 */
	let {
		b,
		f,
		siteName,
		paidCents = 0,
		dueCents = 0,
		withPass = false,
		shares = false,
		payable,
		pay,
		portal = false
	}: {
		b: Schemas['ManagedBooking'];
		/** La firma del link. */
		f: string;
		siteName: string;
		/** Già pagato da chi ha prenotato: con l'annullo resta da rimborsare o a credito. */
		paidCents?: number;
		/** Ancora da pagare: con l'annullo non è più dovuto. */
		dueCents?: number;
		/** Pagata con un ingresso del carnet o con l'abbonamento. */
		withPass?: boolean;
		/** Ci sono le quote degli altri partecipanti. */
		shares?: boolean;
		/** Si paga da qui: di serie finché c'è un dovuto. */
		payable?: boolean;
		/** Il pagamento: di serie quello della prenotazione, col codice. */
		pay?: () => Promise<void>;
		/** Dal portale (con l'accesso) i giorni si leggono dallo spazio, non dalla pagina pubblica. */
		portal?: boolean;
	} = $props();

	const long = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long',
			hour: '2-digit',
			minute: '2-digit'
		});
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const signed = (action: string) =>
		`/public/bookings/${encodeURIComponent(b.code)}/${action}?${new URLSearchParams({ f })}`;
	const open = $derived(bookingOpen(b.status));
	const future = $derived(new Date(b.starts_at) > new Date());
	// annullabile online fino a un momento già passato: il pulsante resta, spento, col perché
	const closed = $derived(open && future && !b.can_cancel);
	const canPay = $derived(payable ?? !!b.payment);
	const online = $derived(!!b.payment?.methods.some(isOnline));
	let payDialog: PayDialog;

	let error = $state<string | null>(null);
	let busy = $state(false);
	async function run(work: () => Promise<unknown>) {
		busy = true;
		error = null;
		try {
			await work();
			await reload();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
	let confirmation = $state<Confirmation | null>(null);
	const claim = () =>
		(confirmation = {
			title: m.manage_booking_claim(),
			detail: `${b.space_name} · ${bookingWhen(b.starts_at, b.ends_at)}`,
			action: m.manage_booking_claim(),
			run: () => api(signed('claim'), { method: 'POST' })
		});
	const payNow = () =>
		run(
			pay ??
				(() =>
					payDialog.ask(b.payment!, async (method) => {
						const c = await api<Schemas['Checkout']>('/public/booking-payments', {
							method: 'POST',
							body: { code: b.code, method } satisfies Schemas['BookingPaymentInput']
						});
						location.assign(c.checkout_url);
					}))
		);

	// cambio data: un altro orario libero, con gli stessi turni e persone
	let moving = $state(false);
	let day = $state('');
	let picked = $state<string | null>(null);
	function startMove() {
		moving = true;
		day = new Date(b.starts_at).toLocaleDateString('sv');
		picked = null;
	}
	const move = () =>
		run(async () => {
			await api(signed('reschedule'), {
				method: 'POST',
				body: { starts_at: picked! } satisfies Schemas['RescheduleInput']
			});
			moving = false;
		});

	let cancelling = $state(false);
	const cancel = () => api(signed('cancel'), { method: 'POST' });
</script>

<div class="flex flex-col gap-2 text-sm">
	{#if b.status === 'held' && b.hold_expires_at}
		<p>{m.manage_booking_hold({ time: time(b.hold_expires_at) })}</p>
	{/if}
	{#if b.can_cancel}
		<p class="text-muted-foreground">
			{m.manage_booking_cancel_until({ date: long(b.cancel_until) })}
		</p>
	{:else if closed}
		<p class="text-muted-foreground">
			{m.manage_booking_cancel_closed({ date: long(b.cancel_until), name: siteName })}
		</p>
	{/if}
	{#if b.can_reschedule && b.reschedule_until && !moving}
		<p class="text-muted-foreground">
			{m.manage_booking_reschedule_until({ date: long(b.reschedule_until) })}
		</p>
	{/if}
	{#if moving}
		<Field.FieldGroup class="rounded-md border p-3">
			<!-- i giorni che si prenotano davvero: le date dell'evento in elenco, gli altri a calendario -->
			<div class="@container">
				<div class="grid items-start gap-6 @2xl:grid-cols-[minmax(0,24rem)_1fr]">
					<DayChoice space={b.space_id} open={!portal} bind:day />
					<SlotPicker
						space={b.code}
						{day}
						party={b.party_size}
						priced={false}
						endpoint={`/public/bookings/${encodeURIComponent(b.code)}/slots?${new URLSearchParams({ f })}`}
						bind:picked
					/>
				</div>
			</div>
			{#if b.slots > 1}
				<Field.FieldDescription>
					{m.manage_booking_reschedule_slots({ count: b.slots })}
				</Field.FieldDescription>
			{/if}
			<div class="flex flex-col gap-2 sm:flex-row">
				<Button disabled={busy || !picked} onclick={move}>
					{m.manage_booking_reschedule_confirm()}
				</Button>
				<Button variant="ghost" onclick={() => (moving = false)}>{m.cancel()}</Button>
			</div>
		</Field.FieldGroup>
	{/if}
	{#if error}<ErrorAlert message={error} />{/if}
</div>

{#if canPay || b.can_claim || b.can_cancel || closed || (b.can_reschedule && !moving)}
	<div class="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
		{#if b.can_claim}
			<Button disabled={busy} onclick={claim}>{m.manage_booking_claim()}</Button>
		{/if}
		{#if canPay}
			<Button disabled={busy} onclick={payNow}>
				{online ? m.portal_pay_now({ amount: money(dueCents || b.amount_cents) }) : m.pay_how()}
			</Button>
		{/if}
		{#if b.can_reschedule && !moving}
			<Button variant="outline" disabled={busy} onclick={startMove}>
				{m.manage_booking_reschedule()}
			</Button>
		{/if}
		{#if b.can_cancel || closed}
			<Button variant="destructive" disabled={busy || closed} onclick={() => (cancelling = true)}>
				{b.status === 'waitlist' ? m.booking_leave_waitlist() : m.manage_booking_cancel()}
			</Button>
		{/if}
	</div>
{/if}

<FormDialog
	bind:open={cancelling}
	title={b.status === 'waitlist'
		? m.booking_leave_waitlist_confirm()
		: m.manage_booking_cancel_confirm()}
	description={`${b.space_name} · ${bookingWhen(b.starts_at, b.ends_at)}`}
	submitLabel={b.status === 'waitlist' ? m.booking_leave_waitlist() : m.manage_booking_cancel()}
	cancelLabel={m.booking_keep()}
	doneMessage={m.booking_cancelled_done()}
	destructive
	onsubmit={cancel}
>
	<ul class="flex list-disc flex-col gap-1.5 pl-5 text-sm">
		<li>{b.status === 'waitlist' ? m.booking_cancel_waitlist() : m.booking_cancel_frees()}</li>
		{#if paidCents > 0}
			<li>{m.booking_cancel_paid({ amount: money(paidCents), name: siteName })}</li>
		{/if}
		{#if dueCents > 0 && b.status !== 'waitlist'}
			<li>{m.booking_cancel_due({ amount: money(dueCents) })}</li>
		{/if}
		{#if withPass}<li>{m.booking_cancel_pass()}</li>{/if}
		{#if shares}<li>{m.booking_cancel_shares()}</li>{/if}
		<li>{m.booking_cancel_final()}</li>
	</ul>
</FormDialog>

<PayDialog bind:this={payDialog} />

<ConfirmDialog bind:confirmation />
