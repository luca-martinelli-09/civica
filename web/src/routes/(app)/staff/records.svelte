<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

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
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	async function approve(id: string) {
		error = null;
		try {
			await api(`/expense-claims/${id}/decision`, {
				method: 'POST',
				body: { approve: true, reason: null } satisfies Schemas['ClaimDecision']
			});
			await invalidateAll();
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
	let policy = $state({
		entity: '',
		insurer: '',
		number: '',
		from: '',
		to: '',
		covers: [] as string[]
	});
	const savePolicy = () =>
		api('/insurance-policies', {
			method: 'POST',
			body: {
				legal_entity_id: policy.entity,
				insurer: policy.insurer,
				number: policy.number,
				covers: policy.covers,
				valid_from: policy.from,
				valid_to: policy.to,
				note: null
			} satisfies Schemas['InsurancePolicyInput']
		});
	const statusLabel: Record<string, () => string> = {
		submitted: m.staff_claim_submitted,
		approved: m.staff_claim_approved,
		rejected: m.staff_claim_rejected
	};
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
	{#if c.status === 'submitted'}
		<RowMenu
			name={c.person_name}
			actions={[
				{ label: m.staff_approve(), onselect: () => approve(c.id) },
				{
					label: m.staff_reject(),
					onselect: () => ((rejecting = c.id), (reason = ''), (rejectOpen = true))
				}
			]}
		/>
	{/if}
{/snippet}

{#if error}<ErrorAlert message={error} />{/if}

<div class="grid gap-4 lg:grid-cols-2">
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.staff_thresholds({ year })}</h2></Card.Title>
			<Card.Description>{m.staff_thresholds_hint()}</Card.Description>
		</Card.Header>
		<Card.Content>
			{#if thresholds.length === 0}
				<p class="text-sm text-muted-foreground">{m.staff_no_sport_work()}</p>
			{:else}
				<ul class="flex flex-col divide-y text-sm">
					{#each thresholds as t (t.person_id)}
						<li class="flex flex-wrap items-center gap-2 py-1.5">
							<span class="flex flex-1 flex-col">
								<span>{t.person_name}</span>
								<span class="text-muted-foreground">
									{m.staff_threshold_detail({
										ours: money(t.ours_cents),
										others: t.declared ? money(t.others_cents) : m.staff_not_declared()
									})}
								</span>
							</span>
							<span class="tabular-nums">{money(t.total_cents)}</span>
							{#if t.crossed_cents}
								<Badge variant="destructive"
									>{m.staff_over({ amount: money(t.crossed_cents) })}</Badge
								>
							{:else if t.near_cents}
								<Badge variant="outline">{m.staff_near({ amount: money(t.near_cents) })}</Badge>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.staff_claims()}</h2></Card.Title>
			<Card.Description>{m.staff_claims_hint()}</Card.Description>
		</Card.Header>
		<Card.Content>
			{#if claims.length === 0}
				<p class="text-sm text-muted-foreground">{m.staff_no_claims()}</p>
			{:else}
				<DataTable
					rows={claims}
					key={(c) => c.id}
					name={(c) => c.person_name}
					label={m.staff_claims()}
					columns={claimColumns}
					menu={claimMenu}
				/>
			{/if}
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.staff_policies()}</h2></Card.Title>
			{#if coverage.volunteers > 0 && coverage.insured}
				<Card.Description>
					{m.staff_volunteers_count({ count: coverage.volunteers })} · {m.staff_insured()}
				</Card.Description>
			{/if}
			<Card.Action>
				<Button
					size="sm"
					variant="outline"
					onclick={() => (
						(policy = {
							entity: entities[0]?.id ?? '',
							insurer: '',
							number: '',
							from: '',
							to: '',
							covers: ['volunteers']
						}),
						(policyOpen = true)
					)}
				>
					{m.staff_add_policy()}
				</Button>
			</Card.Action>
		</Card.Header>
		<Card.Content class="flex flex-col gap-3">
			{#if coverage.volunteers > 0 && !coverage.insured}
				<Alert.Root variant="destructive">
					<TriangleAlertIcon />
					<Alert.Title>{m.staff_not_insured()}</Alert.Title>
					<Alert.Description>{m.staff_not_insured_hint()}</Alert.Description>
				</Alert.Root>
			{/if}
			{#if policies.length === 0}
				<p class="text-sm text-muted-foreground">{m.staff_no_policies()}</p>
			{:else}
				<ul class="flex flex-col divide-y text-sm">
					{#each policies as p (p.id)}
						<li class="flex flex-wrap items-center gap-2 py-1.5">
							<span class="flex flex-1 flex-col">
								<span>{p.insurer} · {p.number}</span>
								<span class="text-muted-foreground">
									{p.covers.map((c) => covers.find(([k]) => k === c)?.[1]() ?? c).join(', ')} · {day(
										p.valid_from
									)} – {day(p.valid_to)}
								</span>
							</span>
							{#if p.expiring}<Badge variant="destructive">{m.staff_policy_expiring()}</Badge>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</Card.Content>
	</Card.Root>
</div>

<FormDialog bind:open={policyOpen} title={m.staff_add_policy()} onsubmit={savePolicy}>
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
