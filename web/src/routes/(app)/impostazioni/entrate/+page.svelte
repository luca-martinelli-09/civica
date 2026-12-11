<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { treatmentLabel } from '#lib/revenue.js';
	import { slug } from '#lib/slug.js';
	import PlansCard from './plans-card.svelte';
	import RulesCard from './rules-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const nature = (code: string) => data.natures.find((n) => n.code === code);
	let open = $state(false);
	let editing = $state(false);
	let form = $state<Schemas['RevenueCategory']>({
		code: '',
		name: '',
		revenue_nature_code: '',
		active: true
	});

	function edit(c?: Schemas['RevenueCategory']) {
		editing = !!c;
		form = c
			? { ...c }
			: { code: '', name: '', revenue_nature_code: data.natures[0]?.code ?? '', active: true };
		open = true;
	}

	const save = () =>
		api('/revenue-categories', {
			method: 'PUT',
			body: { ...form, code: form.code || slug(form.name) } satisfies Schemas['RevenueCategory']
		});

	type C = Schemas['RevenueCategory'];
	const columns: Column<C>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.revenue_nature(), cell: natureCell }
	];
</script>

{#snippet nameCell(c: C)}<span class="font-medium">{c.name}</span>{/snippet}
{#snippet natureCell(c: C)}{nature(c.revenue_nature_code)?.name ?? c.revenue_nature_code}{/snippet}
{#snippet menu(c: C)}
	<RowMenu name={c.name} actions={[{ label: m.edit(), onselect: () => edit(c) }]} />
{/snippet}

<svelte:head><title>{m.revenue_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.revenue_title()} description={m.revenue_description()}>
	<Button onclick={() => edit()}>
		<PlusIcon data-icon="inline-start" />
		{m.revenue_new()}
	</Button>
</PageHeader>

<div class="grid gap-4 lg:grid-cols-2">
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.revenue_categories()}</h2></Card.Title>
			{#if data.categories.length === 0}
				<Card.Description>{m.revenue_empty()}</Card.Description>
			{/if}
		</Card.Header>
		{#if data.categories.length > 0}
			<Card.Content>
				<DataTable
					rows={data.categories}
					key={(c) => c.code}
					name={(c) => c.name}
					label={m.revenue_categories()}
					{columns}
					{menu}
					muted={(c) => !c.active}
				/>
			</Card.Content>
		{/if}
	</Card.Root>

	<PlansCard plans={data.plans} />
	<RulesCard rules={data.rules} catalog={data.catalog} />

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.revenue_natures()}</h2></Card.Title>
			<Card.Description>{m.revenue_natures_description()}</Card.Description>
		</Card.Header>
		<Card.Content>
			<ul class="flex flex-col gap-2 text-sm">
				{#each data.natures as n (n.code)}
					<li class="flex items-center justify-between gap-3">
						<span>{n.name}</span>
						<Badge variant="outline">{treatmentLabel[n.treatment]?.() ?? n.treatment}</Badge>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
</div>

<FormDialog bind:open title={editing ? form.name : m.revenue_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="revenue-name">{m.org_name()}</Field.FieldLabel>
			<Input id="revenue-name" required bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="revenue-nature">{m.revenue_nature()}</Field.FieldLabel>
			<Choice
				id="revenue-nature"
				items={data.natures.map((n) => ({ value: n.code, label: n.name }))}
				bind:value={form.revenue_nature_code}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="revenue-active">{m.checks_active()}</Field.FieldLabel>
			<Switch id="revenue-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
