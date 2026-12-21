<script lang="ts">
	import { today } from '#lib/format.js';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { resolve } from '$app/paths';
	import { ApiError } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PayDialog from '#lib/components/app/pay-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { bookingWhen } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { enrollmentStatus } from '../../../(app)/offerte/status.js';
	import { payRates, dues } from '../../rate.js';
	import type { PageProps } from './$types';

	/**
	 * Un'iscrizione della famiglia: cosa vuol dire lo stato, le scelte, le rate con il pagamento
	 * online e le ricevute, le prossime lezioni. Ritiro e cambi di scelta li fa la segreteria.
	 */
	let { data }: PageProps = $props();
	const e = $derived(data.enrollment);
	const person = $derived(data.detail.person);
	const charges = $derived(data.detail.charges.filter((c) => c.offer_id === e.offer_id));
	const open = $derived(dues([data.detail]).filter((i) => i.offer_id === e.offer_id));
	const total = $derived(open.reduce((s, i) => s + i.left, 0));
	// si paga ciò che è scaduto o scade oggi, se no la prossima rata; il resto a parte
	const now = $derived.by(() => {
		const due = open.filter((i) => i.due_date <= today());
		return due.length ? due : open.slice(0, 1);
	});
	const nowTotal = $derived(now.reduce((s, i) => s + i.left, 0));
	const installments = $derived(new Set(charges.flatMap((c) => c.installments.map((i) => i.id))));
	const payments = $derived(
		data.detail.payments.filter((p) =>
			p.allocations.some((a) => installments.has(a.installment_id))
		)
	);
	const hints: Record<string, () => string> = {
		active: m.portal_enrollment_hint_active,
		waitlisted: m.portal_enrollment_hint_waitlisted,
		place_offered: m.portal_enrollment_hint_place_offered,
		pending_approval: m.portal_enrollment_hint_pending_approval,
		pending_payment: m.portal_enrollment_hint_pending_payment,
		pending_signature: m.portal_signature_missing,
		trial: m.portal_enrollment_hint_trial,
		suspended: m.portal_enrollment_hint_suspended,
		withdrawn: m.portal_enrollment_hint_withdrawn,
		transferred: m.portal_enrollment_hint_transferred,
		rejected: m.portal_enrollment_hint_rejected,
		completed: m.portal_enrollment_hint_completed
	};
	const tone = (s: string) =>
		s === 'active'
			? ('success' as const)
			: ['pending_payment', 'pending_signature', 'place_offered'].includes(s)
				? ('warning' as const)
				: ('muted' as const);

	let error = $state<string | null>(null);
	let payDialog: PayDialog;
	let busy = $state(false);
	async function pay(rows: typeof open) {
		busy = true;
		error = null;
		try {
			await payRates(
				payDialog,
				rows.map((i) => i.id)
			);
		} catch (err) {
			error = err instanceof ApiError ? err.message : m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{e.offer_name} · {data.site.name}</title></svelte:head>

<PageHeader
	title={e.offer_name}
	crumbs={[{ label: m.portal_nav_mine(), href: `${resolve('/portale/agenda')}?vista=elenco` }]}
>
	<Chip tone={tone(e.status)}>{enrollmentStatus[e.status]?.() ?? e.status}</Chip>
</PageHeader>

<PageSection title={m.portal_enrollment_details()}>
	<p class="text-sm">{hints[e.status]?.() ?? ''}</p>
	<DescList
		items={[
			{ label: m.portal_enrollment_who(), value: `${person.first_name} ${person.last_name}` },
			{ label: m.portal_enrollment_choices(), value: e.choices.join(' · ') },
			{ label: m.portal_enrollment_since(), value: date(e.created_at) }
		].filter((i) => i.value)}
	/>
	<p class="text-sm text-muted-foreground">
		{m.portal_enrollment_change_hint({ name: data.site.name })}
	</p>
</PageSection>

<PageSection title={m.portal_payments()}>
	{#if charges.length === 0}
		<p class="text-sm text-muted-foreground">{m.portal_enrollment_no_charges()}</p>
	{/if}
	{#each charges as c (c.id)}
		<div class="flex flex-col gap-1">
			<h3 class="flex flex-wrap items-center gap-2 font-medium">
				{c.description}
				{#if c.cancelled}<Chip tone="muted">{m.portal_charge_cancelled()}</Chip>
				{:else if c.free}<Chip tone="success">{m.booking_free()}</Chip>{/if}
			</h3>
			<ul class="flex flex-col divide-y text-sm">
				{#each c.installments.filter((i) => !i.cancelled) as i (i.id)}
					{@const left = i.amount_cents - i.paid_cents}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2">
						<span class="text-muted-foreground">
							{#if left > 0 && open.some((o) => o.id === i.id && o.overdue)}
								<Chip tone="danger">{m.portal_overdue({ date: date(i.due_date) })}</Chip>
							{:else}
								{m.portal_due({ date: date(i.due_date) })}
							{/if}
						</span>
						<span class="flex items-center gap-2">
							<span class="tabular-nums">{money(i.amount_cents)}</span>
							{#if !c.cancelled && left <= 0}
								<Chip tone="success">{m.portal_paid()}</Chip>
							{:else if !c.cancelled && i.paid_cents > 0}
								<Chip tone="warning">{m.portal_left_to_pay({ amount: money(left) })}</Chip>
							{/if}
						</span>
					</li>
				{/each}
			</ul>
		</div>
	{/each}
	{#if error}<ErrorAlert message={error} />{/if}
	{#if open.length}
		{#if person.can_pay}
			<div class="flex flex-col gap-2 sm:flex-row">
				<Button disabled={busy} onclick={() => pay(now)}>
					{m.portal_pay_now({ amount: money(nowTotal) })}
				</Button>
				{#if now.length < open.length}
					<Button variant="outline" disabled={busy} onclick={() => pay(open)}>
						{m.portal_pay_all({ amount: money(total) })}
					</Button>
				{/if}
			</div>
		{:else}
			<p class="text-sm text-muted-foreground">{m.booking_pay_ask({ name: data.site.name })}</p>
		{/if}
	{/if}
	{#if payments.length}
		<div class="flex flex-col gap-1">
			<h3 class="type-label">{m.portal_receipts()}</h3>
			<ul class="flex flex-col divide-y">
				{#each payments as p (p.id)}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2">
						<span class="flex flex-col">
							<span class="font-medium tabular-nums">{money(p.amount_cents)}</span>
							<span class="text-sm text-muted-foreground">
								{date(p.received_on ?? p.created_at)}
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
		</div>
	{/if}
</PageSection>

<PageSection title={m.portal_enrollment_lessons()} count={data.lessons.length}>
	{#snippet action()}
		<Button
			variant="outline"
			size="sm"
			href="{resolve('/portale/persona/[id]', { id: person.id })}#registro"
			>{m.portal_enrollment_register()}</Button
		>
	{/snippet}
	{#if data.lessons.length === 0}
		<EmptyState title={m.portal_enrollment_no_lessons()} />
	{:else}
		<ul class="-my-2 flex flex-col divide-y">
			{#each data.lessons as l (l.id)}
				<li class="flex flex-wrap items-center justify-between gap-2 py-2 text-sm">
					<span class="first-letter:uppercase">{bookingWhen(l.starts_at, l.ends_at)}</span>
					{#if l.notified}<Chip tone="muted">{m.register_notified()}</Chip>
					{:else if l.state_label}<Chip tone="muted">{l.state_label}</Chip>{/if}
				</li>
			{/each}
		</ul>
	{/if}
</PageSection>

<PayDialog bind:this={payDialog} />
