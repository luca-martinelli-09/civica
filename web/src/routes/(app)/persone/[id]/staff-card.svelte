<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { longDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { classLabel, rateLabel, type Rate } from '../../staff/staff.js';

	/** Gli incarichi della persona, i compensi e i rimborsi spese; si gestiscono da Collaboratori. */
	let {
		engagements,
		compensations,
		claims
	}: {
		engagements: Schemas['Engagement'][];
		compensations: Schemas['Compensation'][];
		claims: Schemas['ExpenseClaim'][];
	} = $props();
	const claimStatus: Record<string, () => string> = {
		submitted: m.staff_claim_submitted,
		approved: m.staff_claim_approved,
		rejected: m.staff_claim_rejected
	};
	type E = Schemas['Engagement'];
	type P = Schemas['Compensation'];
	type C = Schemas['ExpenseClaim'];
	const engagementColumns: Column<E>[] = [
		{ label: m.staff_role(), cell: roleCell, primary: true },
		{ label: m.staff_classification(), cell: classCell },
		{ label: m.exp_col_section(), cell: sectionCell, from: 'lg' },
		{ label: m.staff_period(), cell: engagementPeriodCell },
		{ label: m.staff_rate(), cell: rateCell, right: true, end: true }
	];
	const compensationColumns: Column<P>[] = [
		{ label: m.staff_period(), cell: compensationPeriodCell, primary: true },
		{ label: m.pay_col_amount(), cell: compensationAmountCell, right: true, end: true },
		{ label: m.pay_col_status(), cell: compensationStatusCell, has: (c) => !!c.payout_batch_id }
	];
	const claimColumns: Column<C>[] = [
		{ label: m.pay_col_description(), cell: descriptionCell, primary: true },
		{ label: m.pay_col_date(), cell: claimDateCell },
		{ label: m.pay_col_status(), cell: claimStatusCell },
		{ label: m.pay_col_amount(), cell: claimAmountCell, right: true, end: true }
	];
</script>

{#snippet roleCell(e: E)}<span class="font-medium">{e.role_label}</span>{/snippet}
{#snippet classCell(e: E)}{classLabel(e.classification)}{/snippet}
{#snippet sectionCell(e: E)}{e.section_name}{/snippet}
{#snippet engagementPeriodCell(e: E)}
	{longDate(e.valid_from)}{e.valid_to ? ` – ${longDate(e.valid_to)}` : ''}
{/snippet}
{#snippet rateCell(e: E)}{rateLabel(e.rate as Rate)}{/snippet}

{#snippet compensationPeriodCell(c: P)}
	{longDate(c.period_start)} – {longDate(c.period_end)}
{/snippet}
{#snippet compensationAmountCell(c: P)}{money(c.amount_cents)}{/snippet}
{#snippet compensationStatusCell(c: P)}
	{#if c.payout_batch_id}<Badge variant="secondary">{m.staff_claim_paid()}</Badge>{/if}
{/snippet}

{#snippet descriptionCell(c: C)}
	<span class="flex flex-col">
		<span>{c.description}</span>
		{#if c.rejection_reason}
			<span class="text-xs text-muted-foreground">{c.rejection_reason}</span>
		{/if}
	</span>
{/snippet}
{#snippet claimDateCell(c: C)}{longDate(c.incurred_on)}{/snippet}
{#snippet claimStatusCell(c: C)}
	<Badge variant={c.status === 'approved' ? 'secondary' : 'outline'}>
		{c.paid ? m.staff_claim_paid() : claimStatus[c.status]?.()}
	</Badge>
{/snippet}
{#snippet claimAmountCell(c: C)}{money(c.amount_cents)}{/snippet}

{#if engagements.length}
	<PageSection bare title={m.staff_engagements()}>
		<DataTable
			rows={engagements}
			key={(e) => e.id}
			label={m.staff_engagements()}
			columns={engagementColumns}
		/>
	</PageSection>
{/if}

{#if compensations.length}
	<PageSection bare title={m.person_staff_compensations()}>
		<DataTable
			rows={compensations}
			key={(c) => c.id}
			label={m.person_staff_compensations()}
			columns={compensationColumns}
		/>
	</PageSection>
{/if}

{#if claims.length}
	<PageSection bare title={m.staff_claims()}>
		<DataTable rows={claims} key={(c) => c.id} label={m.staff_claims()} columns={claimColumns} />
	</PageSection>
{/if}
