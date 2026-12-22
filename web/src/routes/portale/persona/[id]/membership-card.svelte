<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Lo storico da socio di una persona: lo stato di oggi, le quote periodo per periodo e gli stati
	 * che ha avuto.
	 */
	let { membership: s, many }: { membership: Schemas['PortalMembership']; many: boolean } =
		$props();

	const lapsed = $derived(!s.ended_on && !!s.covered_until && s.covered_until < today());
	const since = $derived(s.admitted_on ? date(s.admitted_on) : s.admitted_year?.toString());

	type Fee = Schemas['PortalFee'];
	const fees: Record<string, { label: () => string; tone: 'success' | 'warning' | 'muted' }> = {
		paid: { label: m.portal_fee_paid, tone: 'success' },
		included: { label: m.portal_fee_paid, tone: 'success' },
		due: { label: m.portal_fee_due, tone: 'warning' },
		exempt: { label: m.portal_fee_exempt, tone: 'muted' },
		recorded: { label: m.portal_fee_recorded, tone: 'muted' }
	};
	const detail = (f: Fee) => {
		if (f.status === 'paid')
			return [money(f.paid_cents), f.paid_on && m.portal_fee_paid_on({ date: date(f.paid_on) })]
				.filter(Boolean)
				.join(' · ');
		if (f.status === 'due')
			return m.portal_left_to_pay({ amount: money((f.amount_cents ?? 0) - f.paid_cents) });
		if (f.status === 'included' && f.offer_name)
			return m.portal_fee_included({ name: f.offer_name });
		return '';
	};
	const span = (x: Schemas['PortalStatus']) =>
		x.from && x.to
			? m.portal_status_between({ from: date(x.from), to: date(x.to) })
			: x.from
				? m.portal_status_since({ date: date(x.from) })
				: x.to
					? m.portal_status_until({ date: date(x.to) })
					: '';
</script>

<PageSection
	title={many ? m.portal_member_history_of({ name: s.entity_name }) : m.portal_member_history()}
>
	<div class="flex flex-col gap-1">
		<div class="flex flex-wrap items-center gap-2">
			<span class="font-medium">
				{[s.type_name, m.card_number({ number: s.member_number })].filter(Boolean).join(' · ')}
			</span>
			{#if s.ended_on}
				<Chip tone="muted">{m.portal_member_ended({ date: date(s.ended_on) })}</Chip>
			{:else if s.status_label}
				<Chip tone={s.valid ? 'success' : 'warning'}>{s.status_label}</Chip>
			{/if}
		</div>
		<p class="text-sm text-muted-foreground">
			{[
				since && m.portal_member_since({ date: since }),
				lapsed && m.portal_member_lapsed({ date: date(s.covered_until!) })
			]
				.filter(Boolean)
				.join(' · ')}
		</p>
	</div>

	{#if s.fees.length}
		<section class="flex flex-col gap-1">
			<h3 class="text-sm font-semibold">{m.portal_member_fees()}</h3>
			<ul class="flex flex-col divide-y">
				{#each s.fees as f (f.starts_on)}
					<li class="flex min-h-11 items-center gap-3 py-2">
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="tabular-nums">{date(f.starts_on)} – {date(f.ends_on)}</span>
							{#if detail(f)}<span class="text-sm text-muted-foreground">{detail(f)}</span>{/if}
						</span>
						<Chip tone={fees[f.status].tone}>{fees[f.status].label()}</Chip>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if s.statuses.length}
		<section class="flex flex-col gap-3">
			<h3 class="text-sm font-semibold">{m.portal_member_statuses()}</h3>
			<ol class="relative ml-1.5 flex flex-col gap-4 border-l pl-5">
				{#each s.statuses as x, i (i)}
					<li class="relative">
						<span
							class={[
								'absolute top-1.5 -left-[1.5625rem] size-2.5 rounded-full ring-4 ring-card',
								x.valid ? 'bg-success' : 'bg-warning'
							]}
							aria-hidden="true"
						></span>
						<p class="text-sm font-medium">{x.label}</p>
						<p class="text-sm text-muted-foreground tabular-nums">{span(x)}</p>
					</li>
				{/each}
			</ol>
		</section>
	{/if}
</PageSection>
