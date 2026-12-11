<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { seasons }: { seasons: Schemas['Season'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state<Schemas['SeasonInput']>({
		code: '',
		starts_on: '',
		ends_on: '',
		status: 'draft'
	});

	const statusLabel: Record<string, () => string> = {
		draft: m.season_draft,
		open: m.season_open,
		closed: m.season_closed
	};
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	/** La prossima stagione proposta: settembre–agosto dopo l'ultima. */
	function next(): Schemas['SeasonInput'] {
		const last = seasons[0];
		const year = last ? new Date(last.ends_on).getFullYear() : new Date().getFullYear();
		return {
			code: `${year}/${String(year + 1).slice(2)}`,
			starts_on: `${year}-09-01`,
			ends_on: `${year + 1}-08-31`,
			status: 'draft'
		};
	}

	function edit(season?: Schemas['Season']) {
		editing = season?.id ?? null;
		form = season ? { ...season, status: season.status as Schemas['SeasonStatus'] } : next();
		open = true;
	}

	const save = () =>
		editing
			? api(`/seasons/${editing}`, { method: 'PUT', body: form })
			: api('/seasons', { method: 'POST', body: form });

	type S = Schemas['Season'];
	const columns: Column<S>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.seasons_col_period(), cell: periodCell },
		{ label: m.season_status(), cell: statusCell, end: true }
	];
</script>

{#snippet nameCell(s: S)}<span class="font-medium">{s.code}</span>{/snippet}
{#snippet periodCell(s: S)}{date(s.starts_on)} – {date(s.ends_on)}{/snippet}
{#snippet statusCell(s: S)}
	<Badge variant={s.status === 'open' ? 'default' : 'secondary'}>
		{statusLabel[s.status]?.() ?? s.status}
	</Badge>
{/snippet}
{#snippet menu(s: S)}
	<RowMenu name={s.code} actions={[{ label: m.edit(), onselect: () => edit(s) }]} />
{/snippet}

<PageSection title={m.org_seasons()}>
	{#snippet description()}{m.org_seasons_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.org_season_new()}
		</Button>
	{/snippet}
	{#if seasons.length === 0}
		<p class="text-sm text-muted-foreground">{m.org_seasons_empty()}</p>
	{:else}
		<DataTable
			rows={seasons}
			key={(s) => s.id}
			name={(s) => s.code}
			label={m.org_seasons()}
			{columns}
			{menu}
		/>
	{/if}
</PageSection>

<FormDialog bind:open title={editing ? form.code : m.org_season_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="season-code">{m.org_name()}</Field.FieldLabel>
			<Input id="season-code" required bind:value={form.code} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="season-start">{m.season_starts()}</Field.FieldLabel>
				<DatePicker id="season-start" required bind:value={form.starts_on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="season-end">{m.season_ends()}</Field.FieldLabel>
				<DatePicker id="season-end" required bind:value={form.ends_on} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="season-status">{m.season_status()}</Field.FieldLabel>
			<Choice
				id="season-status"
				items={Object.entries(statusLabel).map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.status}
			/>
			<Field.FieldDescription>{m.season_status_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
