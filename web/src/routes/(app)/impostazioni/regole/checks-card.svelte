<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import { operations } from './checks.js';

	let { checks }: { checks: Schemas['Check'][] } = $props();

	const edit = (id: string) => resolve('/(app)/impostazioni/regole/controlli/[id]', { id });

	let error = $state<string | null>(null);
	let flagged = $state<{ name: string; people: Schemas['FlaggedPerson'][] } | null>(null);

	async function people(c: Schemas['Check']) {
		error = null;
		try {
			const list = await api<Schemas['FlaggedPerson'][]>(`/consistency-checks/${c.id}/people`);
			flagged = { name: c.name, people: list };
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	type C = Schemas['Check'];
	const columns: Column<C>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.checks_severity(), cell: severityCell, end: true },
		{ label: m.checks_enforce_on(), cell: enforceCell, from: 'lg' }
	];
</script>

{#snippet nameCell(c: C)}<span class="font-medium">{c.name}</span>{/snippet}
{#snippet severityCell(c: C)}
	<span class="flex flex-wrap gap-1">
		<Badge variant={severityVariant(c.severity)}>{severityLabel(c.severity)}</Badge>
		{#if !c.active}<Badge variant="outline">{m.checks_inactive()}</Badge>{/if}
	</span>
{/snippet}
{#snippet enforceCell(c: C)}
	{c.enforce_on.length
		? c.enforce_on.map((o) => operations[o]?.() ?? o).join(', ')
		: m.checks_enforce_none()}
{/snippet}
{#snippet menu(c: C)}
	<RowMenu
		name={c.name}
		actions={[
			{ label: m.edit(), href: edit(c.id) },
			{ label: m.checks_people_action(), onselect: () => people(c) }
		]}
	/>
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.checks_title()}</h2></Card.Title>
		<Card.Description>
			{checks.length === 0 ? m.checks_empty() : m.checks_description()}
		</Card.Description>
		<Card.Action>
			<Button size="sm" variant="outline" href={edit('nuovo')}>
				<PlusIcon data-icon="inline-start" />
				{m.checks_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	{#if checks.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<DataTable
				rows={checks}
				key={(c) => c.id}
				name={(c) => c.name}
				label={m.checks_title()}
				{columns}
				{menu}
				muted={(c) => !c.active}
			/>
		</Card.Content>
	{/if}
</Card.Root>

<Dialog.Root open={flagged !== null} onOpenChange={(o) => !o && (flagged = null)}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>{flagged ? m.checks_people({ name: flagged.name }) : ''}</Dialog.Title>
		</Dialog.Header>
		{#if flagged?.people.length}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each flagged.people as p (p.id)}
					<li>
						<a
							class="block px-3 py-2 text-sm hover:bg-muted"
							href={resolve('/(app)/persone/[id]', { id: p.id })}
						>
							{p.last_name}
							{p.first_name}
						</a>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="text-sm text-muted-foreground">{m.checks_people_empty()}</p>
		{/if}
	</Dialog.Content>
</Dialog.Root>
