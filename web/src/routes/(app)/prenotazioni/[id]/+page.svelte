<script lang="ts">
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSections from '#lib/components/app/page-sections.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import EnrollmentActivity from '#lib/components/enrollments/enrollment-activity.svelte';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
	import NotesCard from '#lib/components/party/notes-card.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { allDay, bookingStatus, payMethods } from '#lib/booking.js';
	import { movable } from '#lib/booking-calendar.js';
	import { dateTime, time, weekdayDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { answersText, shown } from '#lib/participation.js';
	import { money } from '#lib/revenue.js';
	import MoveDialog from '../move-dialog.svelte';
	import BookingManage from './booking-manage.svelte';
	import GuardiansCard from './guardians-card.svelte';
	import { paymentsOf } from './sections.js';
	import type { PageProps } from './$types';

	/**
	 * La pagina di una prenotazione per la segreteria: in testata lo stato, «Sposta», il menu per
	 * cambiare lo stato (in qualunque stato, anche riaprendo un'annullata; oltre la capienza lo si
	 * conferma) e la scheda della persona; sotto, a schede (`?sezione=`): riepilogo con dati,
	 * modulo, partecipanti e la loro modifica; pagamenti; firme e consensi, se servono; note;
	 * registro delle modifiche. Ogni scheda carica i suoi dati (`+page.ts`).
	 */
	let { data }: PageProps = $props();

	const b = $derived(data.booking);
	const day = $derived(new Date(b.starts_at).toLocaleDateString('sv'));
	const when = $derived(
		allDay(b.starts_at, b.ends_at)
			? `${weekdayDate(b.starts_at)} · ${m.booking_all_day()}`
			: `${weekdayDate(b.starts_at)} · ${time(b.starts_at)}–${time(b.ends_at)}`
	);
	const STAFF = ['confirmed', 'pending', 'no_show', 'waitlist', 'cancelled', 'rejected'];
	const form = $derived(data.space?.form);
	// le risposte con le etichette del modulo dello spazio, mai le chiavi
	const answers = $derived(
		(form?.fields ?? [])
			.filter((f) => (b.answers as Record<string, unknown>)?.[f.key] != null)
			.map((f) => ({
				label: f.label,
				value: shown(f, (b.answers as Record<string, unknown>)[f.key])
			}))
	);

	const tabs = $derived([
		{ id: 'riepilogo', label: m.booking_tab_summary() },
		...(b.charge_id ? [{ id: 'pagamenti', label: m.person_tab_payments() }] : []),
		...(data.minors.length
			? [{ id: 'firme', label: m.booking_tab_signatures(), count: data.minors.length }]
			: []),
		...(data.notes ? [{ id: 'note', label: m.notes_title(), count: data.notes.length }] : []),
		{ id: 'registro', label: m.party_tab_changes() }
	]);

	// «Sposta»: spazio, giorno e turni in una finestra (anche da tastiera e dal telefono)
	let moving = $state(false);

	// il cambio di stato: un dialogo, col motivo se chiude; oltre la capienza si conferma
	let target = $state<string | null>(null);
	let reason = $state('');
	let over = $state(false);
	// annullando, il già pagato si rimborsa o va a credito (la finestra del rimborso dell'incasso)
	// i pagamenti: quelli della scheda, o chiesti quando un cambio di stato chiude
	let fetched = $state<Awaited<ReturnType<typeof paymentsOf>> | null>(null);
	const pay = $derived(data.money ?? fetched);
	// annullando le ripartizioni si liberano: conta quanto ciascun incasso ha messo sulla prenotazione
	const installmentIds = $derived(
		new Set((pay?.charges ?? []).flatMap((c) => c.installments.map((i) => i.id)))
	);
	const onBooking = (p: Schemas['PersonPayment']) =>
		p.allocations
			.filter((a) => installmentIds.has(a.installment_id))
			.reduce((s, a) => s + a.amount_cents, 0);
	const refundable = $derived(
		(pay?.payments ?? []).filter((p) => p.status === 'succeeded' && onBooking(p) > 0)
	);
	let refundAfter = $state(true);
	let actions = $state<PaymentActions>();
	function ask(status: string) {
		target = status;
		reason = '';
		over = false;
		refundAfter = true;
		if ((status === 'cancelled' || status === 'rejected') && b.charge_id && !pay)
			paymentsOf(b).then((loaded) => (fetched = loaded));
	}
	const closes = $derived(target === 'cancelled' || target === 'rejected');
	async function apply() {
		try {
			await api(`/bookings/${b.id}/status`, {
				method: 'POST',
				body: {
					status: target!,
					reason,
					allow_over_capacity: over
				} satisfies Schemas['StatusInput']
			});
		} catch (e) {
			if (e instanceof ApiError && e.code === 'booking.over_capacity') over = true;
			throw e;
		}
		const refund = closes && refundAfter ? refundable[0]?.id : undefined;
		await reload();
		// l'incasso com'è dopo l'annullo, con il disponibile da rimborsare
		const all = refund ? (await paymentsOf(b)).allPayments : [];
		fetched = null;
		const fresh = all.find((p) => p.id === refund);
		if (fresh && fresh.available_cents > 0) actions?.start('refund', fresh);
	}

	type Row = { key: string; name: string; note: string };
	const people = $derived<Row[]>([
		...b.participants.map((p) => ({
			key: `p-${p.person_id}`,
			name: p.name,
			note: p.share_cents
				? `${money(p.share_cents)} · ${p.paid ? m.booking_share_paid() : m.booking_share_due()}`
				: ''
		})),
		...b.attendees.map((a, i) => ({
			key: `a-${i}`,
			name: `${a.first_name} ${a.last_name}`,
			note: answersText(form, a.answers)
		}))
	]);
	const columns: Column<Row>[] = [
		{ label: m.org_name(), cell: rowName, primary: true },
		{ label: m.booking_details(), cell: rowNote }
	];
	// i campi del registro che non dicono niente a chi legge
	const hidden = ['charge_id', 'rate_applied', 'code', 'link_origin', 'booking_id'];
	// il tipo delle rettifiche dell'addebito (importo, sconto, gratis, annullo)
	const kinds: Record<string, () => string> = {
		modification: m.charge_amount_change,
		discount: m.charge_amount_discount,
		write_off: m.charge_amount_free,
		cancellation: m.pay_status_cancelled
	};
	const format = (field: string, v: unknown) => {
		if (field === 'answers') return answersText(form, v) || '—';
		if (field === 'kind' && typeof v === 'string' && kinds[v]) return kinds[v]();
		if (field === 'payment_method' && typeof v === 'string' && payMethods[v])
			return payMethods[v]();
		// una giornata intera: il giorno, non la mezzanotte
		if (field === 'starts_at' && typeof v === 'string' && allDay(b.starts_at, b.ends_at))
			return `${weekdayDate(v.endsWith('Z') ? v : `${v}Z`)} · ${m.booking_all_day()}`;
		return undefined;
	};
	const allDayHidden = $derived(allDay(b.starts_at, b.ends_at) ? ['ends_at'] : []);
</script>

{#snippet rowName(r: Row)}<span class="font-medium">{r.name}</span>{/snippet}
{#snippet rowNote(r: Row)}{r.note}{/snippet}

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
	{#if movable(b)}
		<Button variant="outline" onclick={() => (moving = true)}>{m.booking_move()}</Button>
	{/if}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button {...props} variant="outline">
					{m.booking_manage_apply()}
					<ChevronDownIcon data-icon="inline-end" />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			<DropdownMenu.Group>
				{#each STAFF.filter((s) => s !== b.status) as s (s)}
					<DropdownMenu.Item
						variant={s === 'cancelled' || s === 'rejected' ? 'destructive' : 'default'}
						onSelect={() => ask(s)}
					>
						{bookingStatus[s]?.() ?? s}
					</DropdownMenu.Item>
				{/each}
			</DropdownMenu.Group>
		</DropdownMenu.Content>
	</DropdownMenu.Root>
	<Button
		variant="outline"
		href={`${resolve('/(app)/persone/[id]', { id: b.person_id })}?sezione=prenotazioni`}
	>
		{m.booking_open_person()}
	</Button>
	{#snippet toolbar()}
		<PageSections label={m.booking_tabs()} {tabs} />
	{/snippet}
</PageHeader>

<MoveDialog booking={moving ? b : null} spaces={data.spaces} onclose={() => (moving = false)} />

<FormDialog
	bind:open={() => target !== null, (o) => !o && (target = null)}
	title={`${m.booking_manage_apply()}: ${target ? (bookingStatus[target]?.() ?? '') : ''}`}
	description={closes
		? m.booking_manage_close_hint()
		: ['confirmed', 'pending', 'no_show'].includes(target ?? '') &&
			  ['cancelled', 'rejected', 'waitlist'].includes(b.status)
			? m.booking_manage_reopen_hint()
			: undefined}
	submitLabel={over ? m.booking_manage_over_capacity() : m.booking_manage_apply()}
	destructive={closes}
	onsubmit={apply}
>
	{#if closes}
		<Field.Field>
			<Field.FieldLabel for="bm-reason">{m.booking_manage_reason()}</Field.FieldLabel>
			<Input id="bm-reason" bind:value={reason} />
		</Field.Field>
		{#if refundable.length}
			<SwitchField
				id="bm-refund"
				label={m.booking_manage_refund_after({
					amount: money(refundable.reduce((s, p) => s + onBooking(p), 0))
				})}
				description={m.booking_manage_refund_after_hint()}
				bind:checked={refundAfter}
			/>
		{/if}
	{/if}
</FormDialog>

{#if data.section === 'riepilogo'}
	<div class="grid items-stretch gap-4 md:grid-cols-2">
		<PageSection title={m.booking_details()}>
			<DescList
				items={[
					{ label: m.booking_space(), value: b.space_name },
					{ label: m.booking_when(), value: when.charAt(0).toUpperCase() + when.slice(1) },
					{ label: m.booking_party(), value: b.party_size },
					{
						label: m.booking_manage_payment(),
						value: b.with_pass
							? m.booking_manage_with_pass()
							: b.amount_cents
								? `${money(b.amount_cents)} · ${b.paid || b.due_cents === 0 ? m.booking_share_paid() : m.booking_share_due()}`
								: m.booking_free()
					},
					{ label: m.public_booking_code().replace(/:$/, ''), value: b.code },
					{ label: m.space_tags(), value: b.tags.join(', ') },
					{
						label: m.booking_checked_in(),
						value: b.checked_in_at ? dateTime(b.checked_in_at) : null
					}
				]}
			/>
		</PageSection>
		<PageSection title={m.pform_title()}>
			<DescList
				items={answers.length ? answers : [{ label: m.booking_answers_none(), value: null }]}
			/>
		</PageSection>
	</div>

	{#if people.length}
		<PageSection title={m.booking_people()} count={people.length} bare>
			<DataTable
				rows={people}
				key={(r) => r.key}
				name={(r) => r.name}
				label={m.booking_people()}
				{columns}
			/>
		</PageSection>
	{/if}

	{#key b.id}
		<BookingManage booking={b} space={data.space} movable={movable(b)} suggestions={data.tags} />
	{/key}
{:else if data.section === 'pagamenti'}
	{#if pay?.charges.length && pay.family}
		<ChargesCard
			person={b.person_id}
			charges={pay.charges}
			payments={pay.payments}
			credit={pay.credit}
			payers={[
				{ id: b.person_id, name: b.person_name },
				...pay.family.guardians
					.filter((g) => g.can_pay && !g.valid_to)
					.map((g) => ({ id: g.person_id, name: `${g.first_name} ${g.last_name}` }))
			]}
		/>
	{:else}
		<p class="text-sm text-muted-foreground">{m.booking_payments_none()}</p>
	{/if}
{:else if data.section === 'firme' && data.minors.length}
	<GuardiansCard booking={b.id} minors={data.minors} />
{:else if data.section === 'note' && data.notes}
	<NotesCard path={`/bookings/${b.id}/notes`} notes={data.notes} />
{:else if data.section === 'registro'}
	<EnrollmentActivity
		items={data.activity ?? []}
		statusPrefix="booking_"
		{format}
		hidden={[...hidden, ...allDayHidden]}
	/>
{/if}
<PaymentActions bind:this={actions} />
