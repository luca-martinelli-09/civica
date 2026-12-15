<script lang="ts">
	import CalendarPlusIcon from '@lucide/svelte/icons/calendar-plus';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import MapPinIcon from '@lucide/svelte/icons/map-pin';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { payRates } from '../../rate.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PayDialog from '#lib/components/app/pay-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import BookingEntry from '#lib/components/booking/booking-entry.svelte';
	import BookingManage from '#lib/components/booking/booking-manage.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import {
		allDay,
		bookingOpen,
		bookingStatus,
		bookingStatusHint,
		bookingTone,
		bookingWhen
	} from '#lib/booking.js';
	import { date } from '#lib/format.js';
	import { downloadIcs } from '#lib/ics.js';
	import { methodLabel } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { shown } from '#lib/participation.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/**
	 * Una prenotazione della famiglia: quando e dove, l'ingresso, chi viene e le risposte, il
	 * pagamento con le ricevute, e le azioni (pagare, cambiare data, annullare) con le regole dello
	 * spazio, le stesse della pagina del link dell'email.
	 */
	let { data }: PageProps = $props();
	const d = $derived(data.detail);
	const b = $derived(d.booking);
	const open = $derived(bookingOpen(b.status));
	const ended = $derived(Date.parse(b.ends_at) <= Date.now());
	const when = $derived(bookingWhen(b.starts_at, b.ends_at));
	const paidCents = $derived(open ? data.paid : 0);
	// il dovuto si paga dal portale, coi metodi dello spazio, se chi accede può pagare per lei
	const payable = $derived(
		open && b.status !== 'waitlist' && data.owed > 0 && !!b.installment_id && !!data.person?.can_pay
	);
	let payDialog: PayDialog;
	const pay = () => payRates(payDialog, [b.installment_id!]);

	const SELF = ['Annullata da chi ha prenotato', 'Annullata dal portale', 'Annullata'];
	const answers = $derived((b.answers ?? {}) as Record<string, unknown>);
	const given = (fields: Schemas['FormField'][], a: Record<string, unknown>) =>
		fields
			.filter((f) => a[f.key] !== undefined && a[f.key] !== null && a[f.key] !== '')
			.map((f) => ({ label: f.label, value: shown(f, a[f.key]) }));
	const orderAnswers = $derived(
		given(
			d.form.fields.filter((f) => f.scope !== 'attendee'),
			answers
		)
	);
	const attendeeFields = $derived(d.form.fields.filter((f) => f.scope === 'attendee'));
	const directions = $derived(
		d.location
			? `https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(d.location)}`
			: null
	);

	function addToCalendar() {
		downloadIcs(
			{
				uid: `${b.code ?? b.id}@${location.host}`,
				title: b.space_name,
				starts_at: b.starts_at,
				ends_at: b.ends_at,
				allDay: allDay(b.starts_at, b.ends_at),
				location: d.location,
				description: b.code ? `${m.public_booking_code()} ${b.code}` : null,
				url: location.href
			},
			`prenotazione-${b.code ?? b.id}`
		);
	}
</script>

<svelte:head><title>{b.space_name} · {data.site.name}</title></svelte:head>

<PageHeader
	title={b.space_name}
	crumbs={[{ label: m.portal_nav_mine(), href: `${resolve('/portale/agenda')}?vista=elenco` }]}
>
	<Chip tone={bookingTone(b.status)}>{bookingStatus[b.status]?.() ?? b.status}</Chip>
</PageHeader>

<!-- sul computer l'ingresso (il QR) sta in una colonna stretta a destra, fermo mentre si scorre;
	sul telefono resta subito dopo i dettagli -->
<div class="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_18rem]">
	<PageSection title={m.booking_details()} class="lg:col-start-1">
		<p class="text-sm">{bookingStatusHint[b.status]?.() ?? ''}</p>
		<!-- shortcut: il motivo dell'annullo fatto da sé è un testo fisso del backend, che non serve ripetere -->
		{#if b.status === 'cancelled' || b.status === 'rejected'}
			{#if d.manage?.reason && !SELF.includes(d.manage.reason)}
				<p class="text-sm text-muted-foreground">{m.booking_reason({ reason: d.manage.reason })}</p>
			{/if}
		{/if}
		<DescList
			items={[
				{ label: m.booking_when(), value: when.charAt(0).toUpperCase() + when.slice(1) },
				{ label: m.booking_where(), value: d.location },
				{ label: m.booking_who(), value: b.person_name },
				{ label: m.booking_party(), value: b.party_size },
				{ label: m.booking_code(), value: b.code }
			].filter((i) => i.value != null && i.value !== '')}
		/>
		{#if directions || (open && !ended)}
			<div class="flex flex-col gap-2 sm:flex-row">
				{#if directions}
					<Button variant="outline" href={directions} target="_blank" rel="noopener noreferrer">
						<MapPinIcon data-icon="inline-start" />
						{m.booking_directions()}
					</Button>
				{/if}
				{#if open && !ended}
					<Button variant="outline" onclick={addToCalendar}>
						<CalendarPlusIcon data-icon="inline-start" />
						{m.booking_add_calendar()}
					</Button>
				{/if}
			</div>
		{/if}
	</PageSection>

	{#if d.manage && (d.manage.qr_svg || d.manage.passes.length || d.manage.checked_in_at)}
		<PageSection
			title={m.booking_entry()}
			class="lg:sticky lg:top-6 lg:col-start-2 lg:row-span-6 lg:row-start-1"
		>
			<BookingEntry b={d.manage} />
		</PageSection>
	{/if}

	{#if orderAnswers.length}
		<PageSection title={m.booking_form_answers()} class="lg:col-start-1">
			<DescList items={orderAnswers} />
		</PageSection>
	{/if}

	{#if b.tickets.length || b.attendees.length || b.participants.length}
		<PageSection title={m.booking_people()} class="lg:col-start-1">
			{#if b.tickets.length}
				<ul class="flex flex-col divide-y text-sm">
					{#each b.tickets as t (t.code)}
						<li class="flex justify-between gap-3 py-2">
							<span>{t.label ?? t.code} × {t.quantity}</span>
							{#if t.amount_cents != null}
								<span class="tabular-nums">{money(t.amount_cents * t.quantity)}</span>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
			{#if b.attendees.length}
				<ul class="flex flex-col gap-3">
					{#each b.attendees as a, i (i)}
						<li class="flex flex-col gap-1 rounded-md border p-3">
							<span class="font-medium">{a.first_name} {a.last_name}</span>
							{#if given(attendeeFields, (a.answers ?? {}) as Record<string, unknown>).length}
								<DescList
									items={given(attendeeFields, (a.answers ?? {}) as Record<string, unknown>)}
								/>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
			{#if b.participants.length}
				<div class="flex flex-col gap-1">
					<h3 class="type-label">{m.booking_mates()}</h3>
					<ul class="flex flex-col divide-y text-sm">
						{#each b.participants as p (p.person_id)}
							<li class="flex flex-wrap justify-between gap-2 py-2">
								<span>{p.name}</span>
								<!-- la quota c'è solo se la prenotazione si divide: gratis o non divisa, niente da dire -->
								{#if p.share_cents}
									<span class="text-muted-foreground">
										{money(p.share_cents)} · {p.paid
											? m.booking_share_paid()
											: m.booking_share_due()}
									</span>
								{/if}
							</li>
						{/each}
					</ul>
				</div>
			{/if}
		</PageSection>
	{/if}

	<PageSection title={m.booking_manage_payment()} class="lg:col-start-1">
		{#if b.status === 'waitlist'}
			<p class="text-sm">{m.booking_waitlist_payment_hint()}</p>
		{:else if b.with_pass}
			<p class="text-sm">{m.booking_paid_with_pass()}</p>
		{:else if !b.amount_cents}
			<p class="text-sm">{m.booking_free_hint()}</p>
		{:else}
			<DescList
				items={[
					{ label: m.booking_amount(), value: money(b.amount_cents) },
					...(open || data.paid > 0
						? [{ label: m.booking_paid_amount(), value: money(data.paid) }]
						: []),
					...(open && data.owed > 0
						? [{ label: m.booking_due_amount(), value: money(data.owed) }]
						: [])
				]}
			/>
			{#if b.status === 'cancelled' || b.status === 'rejected'}
				{#if data.payments.some((p) => p.status === 'succeeded')}
					<p class="text-sm text-muted-foreground">
						{m.booking_closed_paid({ name: data.site.name })}
					</p>
				{/if}
			{:else if data.owed > 0 && !payable && b.status !== 'waitlist'}
				<p class="text-sm text-muted-foreground">
					{m.booking_pay_ask({ name: data.site.name })}
				</p>
			{/if}
		{/if}
		{#if data.payments.length}
			<ul class="flex flex-col divide-y">
				{#each data.payments as p (p.id)}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2">
						<span class="flex flex-col">
							<span class="font-medium tabular-nums">{money(p.amount_cents)}</span>
							<span class="text-sm text-muted-foreground">
								{date(p.received_on ?? p.created_at)}{p.method ? ` · ${methodLabel(p.method)}` : ''}
								{#if p.status !== 'succeeded'}· {m.portal_not_paid()}{/if}
							</span>
						</span>
						{#if p.receipt_id}
							<Button
								variant="outline"
								size="sm"
								href="/api/portal/documents/{p.receipt_id}/pdf"
								download
							>
								<FileDownIcon data-icon="inline-start" />
								{m.portal_receipt({ number: p.receipt_number ?? '' })}
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</PageSection>

	{#if d.manage && d.signature}
		<PageSection title={m.booking_changes()} class="lg:col-start-1">
			<BookingManage
				portal
				b={d.manage}
				f={d.signature}
				siteName={data.site.name}
				{paidCents}
				dueCents={open ? data.owed : 0}
				withPass={b.with_pass}
				shares={b.participants.length > 0}
				{payable}
				{pay}
			/>
			{#if !open || ended}
				<p class="text-sm text-muted-foreground">{m.booking_no_changes()}</p>
			{/if}
		</PageSection>
	{:else if payable}
		<Button class="w-full sm:w-auto sm:justify-self-start lg:col-start-1" onclick={pay}>
			{m.portal_pay_now({ amount: money(data.owed) })}
		</Button>
	{/if}
</div>

<PayDialog bind:this={payDialog} />
