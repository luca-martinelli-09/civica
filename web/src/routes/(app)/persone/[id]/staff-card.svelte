<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import CompensationDialog from '../../staff/compensation-dialog.svelte';
	import { classLabel, rateLabel, type Rate } from '../../staff/staff.js';

	/**
	 * Gli incarichi della persona, i compensi e i rimborsi spese. Incarichi e compensi non ancora
	 * pagati si modificano e si eliminano anche da qui; il resto si gestisce da Collaboratori.
	 */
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
	let payOpen = $state(false);
	let editing = $state<Schemas['Compensation'] | null>(null);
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
	{date(e.valid_from)}{e.valid_to ? ` – ${date(e.valid_to)}` : ''}
{/snippet}
{#snippet rateCell(e: E)}{rateLabel(e.rate as Rate)}{/snippet}

{#snippet engagementMenu(e: E)}
	<RowMenu
		name={e.role_label}
		actions={[{ label: m.edit(), href: resolve('/(app)/staff/[id]/modifica', { id: e.id }) }]}
		remove={{
			run: () => api(`/engagements/${e.id}`, { method: 'DELETE' }),
			hint: m.staff_delete_hint()
		}}
	/>
{/snippet}
{#snippet compensationMenu(c: P)}
	{#if !c.payout_batch_id}
		<RowMenu
			name={c.person_name}
			actions={[{ label: m.edit(), onselect: () => ((editing = c), (payOpen = true)) }]}
			remove={{
				run: () => api(`/compensations/${c.id}`, { method: 'DELETE' }),
				hint: m.staff_compensation_delete_hint()
			}}
		/>
	{/if}
{/snippet}
{#snippet compensationPeriodCell(c: P)}
	{date(c.period_start)} – {date(c.period_end)}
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
{#snippet claimDateCell(c: C)}{date(c.incurred_on)}{/snippet}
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
			menu={engagementMenu}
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
			menu={compensationMenu}
		/>
	</PageSection>
{/if}

{#if claims.length}
	<PageSection bare title={m.staff_claims()}>
		<DataTable rows={claims} key={(c) => c.id} label={m.staff_claims()} columns={claimColumns} />
	</PageSection>
{/if}

<CompensationDialog bind:open={payOpen} compensation={editing} />
