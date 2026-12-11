<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { fieldLabel, type Effect } from './price-rules.js';

	/** Regole di prezzo: sconti e maggiorazioni sulle voci scontabili, con condizione ed effetto. */
	let { rules, catalog }: { rules: Schemas['PriceRule'][]; catalog: Schemas['CatalogField'][] } =
		$props();

	function describe(e: Effect) {
		const one = (x: { percent?: number; amount?: number }) =>
			x.percent != null ? `${x.percent}%` : money(x.amount ?? 0);
		const base = e.formula
			? `ƒ ${e.formula}`
			: e.tiers
				? `${fieldLabel(catalog, e.tiers.by)}: ${e.tiers.steps.map((s) => `${s.from} → ${one(s)}`).join(', ')}`
				: one(e);
		return e.max ? `${base} (max ${money(e.max)})` : base;
	}

	const edit = (code: string) => resolve('/(app)/impostazioni/entrate/regole/[code]', { code });

	type R = Schemas['PriceRule'];
	const columns: Column<R>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.prule_col_effect(), cell: effectCell }
	];
</script>

{#snippet nameCell(r: R)}
	<span class="flex flex-wrap items-center gap-2">
		<span class="font-medium">{r.name}</span>
		{#if !r.combinable}<Badge variant="outline">{m.prule_not_combinable()}</Badge>{/if}
	</span>
{/snippet}
{#snippet effectCell(r: R)}{describe(r.effect as Effect)}{/snippet}
{#snippet menu(r: R)}
	<RowMenu
		name={r.name}
		actions={[{ label: m.edit(), href: edit(r.code) }]}
		remove={{ run: () => api(`/price-rules/${r.code}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<Card.Root class="lg:col-span-2">
	<Card.Header>
		<Card.Title><h2>{m.prule_title()}</h2></Card.Title>
		<Card.Description>{rules.length ? m.prule_description() : m.prule_empty()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="outline" href={edit('nuovo')}>
				<PlusIcon data-icon="inline-start" />
				{m.prule_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	{#if rules.length > 0}
		<Card.Content>
			<DataTable
				rows={rules}
				key={(r) => r.code}
				name={(r) => r.name}
				label={m.prule_title()}
				{columns}
				{menu}
				muted={(r) => !r.active}
			/>
		</Card.Content>
	{/if}
</Card.Root>
