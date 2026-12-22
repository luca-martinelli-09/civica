<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** I rendiconti: per cassa di ogni esercizio, delle raccolte fondi e del 5 per mille. */
	let { data }: PageProps = $props();

	type Year = Schemas['CashStatementYear'];
	type Fundraiser = Schemas['FundraisingSummary'];
	type Five = Schemas['FivePerThousandYear'];
	const many = $derived(data.entities.length > 1);
	const entityName = (id: string | null | undefined) =>
		data.entities.find((e) => e.id === id)?.name ?? '';
	const yearHref = (y: Year) =>
		`${resolve('/(app)/contabilita/rendiconti/cassa')}?entita=${y.legal_entity_id}&anno=${y.year}`;
	const fundraiserHref = (f: Fundraiser) =>
		`${resolve('/(app)/contabilita/rendiconti/raccolta/[id]', { id: f.cost_center_id })}?entita=${f.legal_entity_id ?? data.entities[0]?.id ?? ''}`;
	const newFive = resolve('/(app)/contabilita/rendiconti/cinque-per-mille');
	const fiveHref = (f: Five) => `${newFive}?entita=${f.legal_entity_id}&anno=${f.year}`;

	let creating = $state(false);
	let name = $state('');
	const create = () =>
		api('/cost-centers', {
			method: 'POST',
			body: { kind: 'fundraising', name } satisfies Schemas['CostCenterInput']
		});
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- gli indirizzi vengono da resolve() -->
{#snippet yearCell(y: Year)}
	<a class="font-medium underline-offset-4 hover:underline" href={yearHref(y)}>{y.year}</a>
	{#if many}<span class="block text-xs text-muted-foreground">{y.legal_entity_name}</span>{/if}
{/snippet}
{#snippet yearIn(y: Year)}{money(y.in_cents)}{/snippet}
{#snippet yearOut(y: Year)}{money(y.out_cents)}{/snippet}
{#snippet yearResult(y: Year)}{money(y.in_cents - y.out_cents)}{/snippet}

{#snippet frName(f: Fundraiser)}
	<a class="font-medium underline-offset-4 hover:underline" href={fundraiserHref(f)}>{f.name}</a>
	{#if many && f.legal_entity_id}<span class="block text-xs text-muted-foreground"
			>{entityName(f.legal_entity_id)}</span
		>{/if}
{/snippet}
{#snippet frPeriod(f: Fundraiser)}
	{#if f.first_day && f.last_day}{date(f.first_day)} – {date(f.last_day)}{:else}—{/if}
{/snippet}
{#snippet frIn(f: Fundraiser)}{money(f.in_cents)}{/snippet}
{#snippet frOut(f: Fundraiser)}{money(f.out_cents)}{/snippet}
{#snippet frResult(f: Fundraiser)}{money(f.in_cents - f.out_cents)}{/snippet}

{#snippet fiveYear(f: Five)}
	<a class="font-medium underline-offset-4 hover:underline" href={fiveHref(f)}>{f.year}</a>
	{#if many}<span class="block text-xs text-muted-foreground">{entityName(f.legal_entity_id)}</span
		>{/if}
{/snippet}
{#snippet fiveOn(f: Five)}{date(f.received_on)}{/snippet}
{#snippet fiveReceived(f: Five)}{money(f.received_cents)}{/snippet}
{#snippet fiveTotal(f: Five)}{money(f.total_cents)}{/snippet}
<!-- eslint-enable svelte/no-navigation-without-resolve -->

<svelte:head><title>{m.nav_statements()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.nav_statements()} description={m.st_description()} />

<PageSection bare title={m.st_cash()}>
	{#snippet description()}{m.st_cash_hint()}{/snippet}
	<DataTable
		rows={data.years}
		key={(y) => `${y.legal_entity_id} ${y.year}`}
		label={m.st_cash()}
		href={yearHref}
		columns={[
			{ label: m.st_year(), cell: yearCell, primary: true },
			{ label: m.st_incoming(), cell: yearIn, right: true },
			{ label: m.st_outgoing(), cell: yearOut, right: true },
			{ label: m.st_result(), cell: yearResult, right: true, end: true }
		] satisfies Column<Year>[]}
		empty={{ title: m.st_no_years() }}
	/>
</PageSection>

<PageSection bare title={m.st_fundraisers()}>
	{#snippet description()}{m.st_fundraisers_hint()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => ((name = ''), (creating = true))}>
			<PlusIcon data-icon="inline-start" />{m.st_new_fundraiser()}
		</Button>
	{/snippet}
	<DataTable
		rows={data.fundraisers}
		key={(f) => `${f.cost_center_id} ${f.legal_entity_id}`}
		label={m.st_fundraisers()}
		href={fundraiserHref}
		columns={[
			{ label: m.ledger_center_name(), cell: frName, primary: true },
			{ label: m.st_period(), cell: frPeriod },
			{ label: m.st_incoming(), cell: frIn, right: true },
			{ label: m.st_outgoing(), cell: frOut, right: true },
			{ label: m.st_result(), cell: frResult, right: true, end: true }
		] satisfies Column<Fundraiser>[]}
		empty={{ title: m.st_no_fundraisers(), description: m.st_no_fundraisers_hint() }}
	/>
</PageSection>

<PageSection bare title={m.st_five()}>
	{#snippet description()}{m.st_five_hint()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" href={newFive}>
			<PlusIcon data-icon="inline-start" />{m.st_new_five()}
		</Button>
	{/snippet}
	<DataTable
		rows={data.five}
		key={(f) => `${f.legal_entity_id} ${f.year}`}
		label={m.st_five()}
		href={fiveHref}
		columns={[
			{ label: m.st_tax_year(), cell: fiveYear, primary: true },
			{ label: m.st_received_on(), cell: fiveOn },
			{ label: m.st_received(), cell: fiveReceived, right: true },
			{ label: m.st_accounted(), cell: fiveTotal, right: true, end: true }
		] satisfies Column<Five>[]}
		empty={{ title: m.st_no_five() }}
	/>
</PageSection>

<FormDialog
	bind:open={creating}
	title={m.st_new_fundraiser()}
	description={m.st_no_fundraisers_hint()}
	onsubmit={create}
>
	<Field.Field>
		<Field.FieldLabel for="fr-name">{m.ledger_center_name()}</Field.FieldLabel>
		<Input id="fr-name" required bind:value={name} />
	</Field.Field>
</FormDialog>
