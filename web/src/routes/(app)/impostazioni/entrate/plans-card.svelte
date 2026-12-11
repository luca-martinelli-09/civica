<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Piani rate: righe con quota e regola di scadenza; valgono per gli addebiti futuri. */
	let { plans }: { plans: Schemas['InstallmentPlan'][] } = $props();

	type P = Schemas['InstallmentPlan'];

	function describe(rule: Record<string, unknown>) {
		if (rule.kind === 'fixed') return m.plans_rule_fixed_on({ date: String(rule.date) });
		if (rule.kind === 'after_enrollment') return m.plans_rule_after_on({ days: Number(rule.days) });
		return m.plans_rule_monthly_on({ day: Number(rule.day_of_month), count: Number(rule.count) });
	}

	const edit = (code: string) => resolve('/(app)/impostazioni/entrate/piani/[code]', { code });
	const columns: Column<P>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.plans_col_lines(), cell: linesCell }
	];
</script>

{#snippet nameCell(p: P)}<span class="font-medium">{p.name}</span>{/snippet}
{#snippet linesCell(p: P)}
	<span class="text-xs text-muted-foreground">
		{p.lines
			.map((l) => `${l.share_bp / 100}% ${describe(l.due_rule as Record<string, unknown>)}`)
			.join(' · ')}
	</span>
{/snippet}
{#snippet menu(p: P)}
	<RowMenu name={p.name} actions={[{ label: m.edit(), href: edit(p.code) }]} />
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.plans_title()}</h2></Card.Title>
		<Card.Description>{plans.length ? m.plans_description() : m.plans_empty()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="outline" href={edit('nuovo')}>
				<PlusIcon data-icon="inline-start" />
				{m.plans_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	{#if plans.length > 0}
		<Card.Content>
			<DataTable
				rows={plans}
				key={(p) => p.code}
				name={(p) => p.name}
				label={m.plans_title()}
				{columns}
				{menu}
			/>
		</Card.Content>
	{/if}
</Card.Root>
