<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { reload } from '#lib/reload.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { date as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import ClaimFields, { type ClaimForm } from './claim-fields.svelte';

	/** Soglie del lavoro sportivo, rimborsi spese, polizze con la copertura dei volontari. */
	let {
		year,
		thresholds,
		claims,
		policies,
		coverage,
		entities
	}: {
		year: number;
		thresholds: Schemas['ThresholdRow'][];
		claims: Schemas['ExpenseClaim'][];
		policies: Schemas['InsurancePolicy'][];
		coverage: Schemas['VolunteerCoverage'];
		entities: Schemas['LegalEntity'][];
	} = $props();

	let error = $state<string | null>(null);
	async function approve(id: string) {
		error = null;
		try {
			await api(`/expense-claims/${id}/decision`, {
				method: 'POST',
				body: { approve: true, reason: null } satisfies Schemas['ClaimDecision']
			});
			await reload();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}
	let rejecting = $state<string | null>(null);
	let rejectOpen = $state(false);
	let reason = $state('');
	const reject = () =>
		api(`/expense-claims/${rejecting}/decision`, {
			method: 'POST',
			body: { approve: false, reason } satisfies Schemas['ClaimDecision']
		});
	const covers: [string, () => string][] = [
		['volunteers', m.staff_cover_volunteers],
		['members', m.staff_cover_members],
		['activities', m.staff_cover_activities],
		['third_party', m.staff_cover_third_party]
	];
	let policyOpen = $state(false);
	// la polizza da modificare; senza, il modulo ne registra una nuova
	let policyId = $state<string | null>(null);
	let policy = $state({
		entity: '',
		insurer: '',
		number: '',
		from: '',
		to: '',
		covers: [] as string[]
	});
	function newPolicy() {
		policyId = null;
		policy = {
			entity: entities[0]?.id ?? '',
			insurer: '',
			number: '',
			from: '',
			to: '',
			covers: ['volunteers']
		};
		policyOpen = true;
	}
	function editPolicy(p: Policy) {
		policyId = p.id;
		policy = {
			entity: p.legal_entity_id,
			insurer: p.insurer,
			number: p.number,
			from: p.valid_from,
			to: p.valid_to,
			covers: [...p.covers]
		};
		policyOpen = true;
	}
	const savePolicy = () =>
		api(policyId ? `/insurance-policies/${policyId}` : '/insurance-policies', {
			method: policyId ? 'PUT' : 'POST',
			body: {
				legal_entity_id: policy.entity,
				insurer: policy.insurer,
				number: policy.number,
				covers: policy.covers,
				valid_from: policy.from,
				valid_to: policy.to,
				note: policyId ? (policies.find((p) => p.id === policyId)?.note ?? null) : null
			} satisfies Schemas['InsurancePolicyInput']
		});

	// correzione di un rimborso non ancora pagato, con i campi della richiesta
	let claimOpen = $state(false);
	let editingClaim = $state<Schemas['ExpenseClaim'] | null>(null);
	let claim = $state<ClaimForm>({ kind: 'documented', description: '', euros: 0, on: '' });
	function editClaim(c: Schemas['ExpenseClaim']) {
		editingClaim = c;
		claim = {
			kind: c.kind,
			description: c.description,
			euros: c.amount_cents / 100,
			on: c.incurred_on
		};
		claimOpen = true;
	}
	const saveClaim = () =>
		api(`/expense-claims/${editingClaim!.id}`, {
			method: 'PUT',
			body: {
				legal_entity_id: editingClaim!.legal_entity_id,
				kind: claim.kind,
				description: claim.description,
				amount_cents: toCents(claim.euros),
				incurred_on: claim.on
			} satisfies Schemas['ClaimInput']
		});
	const statusLabel: Record<string, () => string> = {
		submitted: m.staff_claim_submitted,
		approved: m.staff_claim_approved,
		rejected: m.staff_claim_rejected
	};
	type Threshold = Schemas['ThresholdRow'];
	type Policy = Schemas['InsurancePolicy'];
	const thresholdColumns: Column<Threshold>[] = [
		{ label: m.members_person(), cell: thresholdPerson, primary: true },
		{ label: m.events_amount(), cell: thresholdTotal, right: true },
		{
			label: m.season_status(),
			cell: thresholdFlag,
			end: true,
			has: (t) => !!(t.crossed_cents || t.near_cents)
		}
	];
	const policyColumns: Column<Policy>[] = [
		{ label: m.staff_insurer(), cell: policyName, primary: true },
		{ label: m.staff_covers(), cell: policyCovers },
		{ label: m.staff_period(), cell: policyPeriod, from: 'lg' },
		{ label: m.season_status(), cell: policyFlag, end: true, has: (p) => p.expiring }
	];
	const claimColumns: Column<Schemas['ExpenseClaim']>[] = [
		{ label: m.members_person(), cell: claimPerson, primary: true },
		{ label: m.invoice_description(), cell: claimDescription },
		{ label: m.economics_date(), cell: claimDate, from: 'lg' },
		{ label: m.economics_kind(), cell: claimKind, from: 'lg' },
		{ label: m.events_amount(), cell: claimAmount, right: true },
		{ label: m.season_status(), cell: claimStatus, end: true }
	];
</script>

{#snippet claimPerson(c: Schemas['ExpenseClaim'])}<span class="font-medium">{c.person_name}</span
	>{/snippet}
{#snippet claimDescription(c: Schemas['ExpenseClaim'])}
	{c.description}{c.rejection_reason ? ` · ${c.rejection_reason}` : ''}
{/snippet}
{#snippet claimDate(c: Schemas['ExpenseClaim'])}{day(c.incurred_on)}{/snippet}
{#snippet claimKind(c: Schemas['ExpenseClaim'])}
	{c.kind === 'documented' ? m.staff_documented() : m.staff_self_certified()}
{/snippet}
{#snippet claimAmount(c: Schemas['ExpenseClaim'])}<span class="tabular-nums"
		>{money(c.amount_cents)}</span
	>{/snippet}
{#snippet claimStatus(c: Schemas['ExpenseClaim'])}
	<Badge variant={c.status === 'approved' ? 'secondary' : 'outline'}>
		{c.paid ? m.staff_claim_paid() : statusLabel[c.status]?.()}
	</Badge>
{/snippet}
{#snippet claimMenu(c: Schemas['ExpenseClaim'])}
	<!-- un rimborso pagato non si tocca più -->
	{#if !c.paid}
		<RowMenu
			name={c.person_name}
			actions={[
				...(c.status === 'submitted'
					? [
							{ label: m.staff_approve(), onselect: () => approve(c.id) },
							{
								label: m.staff_reject(),
								onselect: () => ((rejecting = c.id), (reason = ''), (rejectOpen = true))
							}
						]
					: []),
				{ label: m.edit(), onselect: () => editClaim(c) }
			]}
			remove={{ run: () => api(`/expense-claims/${c.id}`, { method: 'DELETE' }) }}
		/>
	{/if}
{/snippet}
{#snippet policyMenu(p: Policy)}
	<RowMenu
		name={`${p.insurer} · ${p.number}`}
		actions={[{ label: m.edit(), onselect: () => editPolicy(p) }]}
		remove={{ run: () => api(`/insurance-policies/${p.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

{#snippet thresholdPerson(t: Threshold)}
	<span class="font-medium">{t.person_name}</span>
	<span class="block text-xs text-muted-foreground">
		{m.staff_threshold_detail({
			ours: money(t.ours_cents),
			others: t.declared ? money(t.others_cents) : m.staff_not_declared()
		})}
	</span>
{/snippet}
{#snippet thresholdTotal(t: Threshold)}<span class="tabular-nums">{money(t.total_cents)}</span
	>{/snippet}
{#snippet thresholdFlag(t: Threshold)}
	{#if t.crossed_cents}
		<Badge variant="destructive">{m.staff_over({ amount: money(t.crossed_cents) })}</Badge>
	{:else if t.near_cents}
		<Badge variant="outline">{m.staff_near({ amount: money(t.near_cents) })}</Badge>
	{/if}
{/snippet}
{#snippet policyName(p: Policy)}<span class="font-medium">{p.insurer} · {p.number}</span>{/snippet}
{#snippet policyCovers(p: Policy)}
	{p.covers.map((c) => covers.find(([k]) => k === c)?.[1]() ?? c).join(', ')}
{/snippet}
{#snippet policyPeriod(p: Policy)}{day(p.valid_from)} – {day(p.valid_to)}{/snippet}
{#snippet policyFlag()}<Badge variant="destructive">{m.staff_policy_expiring()}</Badge>{/snippet}

{#if error}<ErrorAlert message={error} />{/if}

<!-- tabelle una sotto l'altra, a tutta larghezza -->
<div class="flex flex-col gap-6">
	<PageSection bare title={m.staff_thresholds({ year })}>
		{#snippet description()}{m.staff_thresholds_hint()}{/snippet}
		<DataTable
			rows={thresholds}
			key={(t) => t.person_id}
			label={m.staff_thresholds({ year })}
			columns={thresholdColumns}
			empty={{ title: m.staff_no_sport_work() }}
		/>
	</PageSection>

	<PageSection bare title={m.staff_claims()}>
		{#snippet description()}{m.staff_claims_hint()}{/snippet}
		<DataTable
			rows={claims}
			key={(c) => c.id}
			name={(c) => c.person_name}
			label={m.staff_claims()}
			columns={claimColumns}
			menu={claimMenu}
			empty={{ title: m.staff_no_claims() }}
		/>
	</PageSection>

	<PageSection bare title={m.staff_policies()}>
		{#snippet description()}
			{#if coverage.volunteers > 0 && coverage.insured}
				{m.staff_volunteers_count({ count: coverage.volunteers })} · {m.staff_insured()}
			{/if}
		{/snippet}
		{#snippet action()}
			<Button size="sm" variant="outline" onclick={newPolicy}>
				{m.staff_add_policy()}
			</Button>
		{/snippet}
		{#if coverage.volunteers > 0 && !coverage.insured}
			<Alert.Root variant="destructive">
				<TriangleAlertIcon />
				<Alert.Title>{m.staff_not_insured()}</Alert.Title>
				<Alert.Description>{m.staff_not_insured_hint()}</Alert.Description>
			</Alert.Root>
		{/if}
		<DataTable
			rows={policies}
			key={(p) => p.id}
			label={m.staff_policies()}
			columns={policyColumns}
			menu={policyMenu}
			empty={{ title: m.staff_no_policies() }}
		/>
	</PageSection>
</div>

<FormDialog
	bind:open={policyOpen}
	title={policyId ? m.staff_policy_edit() : m.staff_add_policy()}
	onsubmit={savePolicy}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="po-entity">{m.gov_entity()}</Field.FieldLabel>
				<Choice
					id="po-entity"
					items={entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={policy.entity}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="po-insurer">{m.staff_insurer()}</Field.FieldLabel>
				<Input id="po-insurer" required bind:value={policy.insurer} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="po-number">{m.staff_policy_number()}</Field.FieldLabel>
				<Input id="po-number" required bind:value={policy.number} />
			</Field.Field>
			<div class="grid grid-cols-2 gap-2">
				<Field.Field>
					<Field.FieldLabel for="po-from">{m.gov_from()}</Field.FieldLabel>
					<DatePicker id="po-from" required bind:value={policy.from} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="po-to">{m.staff_until()}</Field.FieldLabel>
					<DatePicker id="po-to" required bind:value={policy.to} />
				</Field.Field>
			</div>
		</div>
		<Field.FieldSet>
			<Field.FieldLegend>{m.staff_covers()}</Field.FieldLegend>
			<div class="flex flex-wrap gap-x-4">
				{#each covers as [code, label] (code)}
					<label class="flex min-h-11 items-center gap-2 text-sm">
						<Checkbox
							checked={policy.covers.includes(code)}
							onCheckedChange={(on) =>
								(policy.covers = on
									? [...policy.covers, code]
									: policy.covers.filter((c) => c !== code))}
						/>
						{label()}
					</label>
				{/each}
			</div>
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={rejectOpen} title={m.staff_reject()} onsubmit={reject}>
	<Field.Field>
		<Field.FieldLabel for="rj-reason">{m.staff_reject_reason()}</Field.FieldLabel>
		<Input id="rj-reason" required bind:value={reason} />
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={claimOpen}
	title={m.staff_claim_edit()}
	description={editingClaim?.person_name}
	onsubmit={saveClaim}
>
	<ClaimFields bind:claim />
</FormDialog>
