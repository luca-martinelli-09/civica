<script lang="ts">
	import DateTimePicker from '#lib/components/app/date-time-picker.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Separator } from '#lib/components/ui/separator/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le occupazioni di uno spazio nelle prossime settimane, con le chiusure da aggiungere o togliere. */
	let { space = $bindable() }: { space: Schemas['Space'] | null } = $props();

	const DAYS = 28;
	const sources: Record<string, () => string> = {
		closure: m.spaces_source_closure,
		occurrence: m.spaces_source_occurrence,
		booking: m.spaces_source_booking,
		event: m.spaces_source_event,
		shared: m.spaces_source_shared
	};
	let occupations = $state<Schemas['Occupation'][]>([]);
	let closure = $state({ starts_at: '', ends_at: '', reason: '' });
	let editing = $state<string | null>(null);
	let error = $state<string | null>(null);
	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	async function load() {
		const from = new Date(new Date().toDateString());
		const to = new Date(from.getTime() + DAYS * 86_400_000);
		occupations = await api<Schemas['Occupation'][]>(
			`/spaces/${space!.id}/occupations?from=${from.toISOString()}&to=${to.toISOString()}`
		);
	}

	$effect(() => {
		if (!space) return;
		closure = { starts_at: '', ends_at: '', reason: '' };
		editing = null;
		error = null;
		load().catch((e) => (error = failed(e)));
	});

	async function close() {
		await api(editing ? `/space-closures/${editing}` : `/spaces/${space!.id}/closures`, {
			method: editing ? 'PUT' : 'POST',
			body: {
				starts_at: new Date(closure.starts_at).toISOString(),
				ends_at: new Date(closure.ends_at).toISOString(),
				reason: closure.reason
			} satisfies Schemas['ClosureInput']
		});
		closure = { starts_at: '', ends_at: '', reason: '' };
		editing = null;
		await load();
	}

	const reopen = async (id: string) => {
		await api(`/space-closures/${id}`, { method: 'DELETE' });
		if (editing === id) editing = null;
		await load();
	};

	const localInput = (iso: string) =>
		new Date(iso).toLocaleString('sv').slice(0, 16).replace(' ', 'T');
	function edit(o: Schemas['Occupation']) {
		editing = o.source_id;
		closure = {
			starts_at: localInput(o.starts_at),
			ends_at: localInput(o.ends_at),
			reason: o.label ?? ''
		};
	}

	type O = Schemas['Occupation'];
	const columns: Column<O>[] = [
		{ label: m.spaces_col_when(), cell: whenCell, primary: true },
		{ label: m.spaces_col_what(), cell: whatCell },
		{ label: m.spaces_col_source(), cell: sourceCell, end: true }
	];
</script>

{#snippet whenCell(o: O)}{dateTime(o.starts_at)} – {dateTime(o.ends_at)}{/snippet}
{#snippet whatCell(o: O)}
	{o.label ?? ''}
	{#if o.origin_space_id !== space?.id}· {m.spaces_from({ name: o.origin_space_name })}{/if}
{/snippet}
{#snippet sourceCell(o: O)}<Badge variant="outline">{sources[o.source]?.() ?? o.source}</Badge
	>{/snippet}
{#snippet menu(o: O)}
	{#if o.source === 'closure'}
		<RowMenu
			name={o.label ?? m.spaces_close()}
			actions={o.origin_space_id === space?.id
				? [{ label: m.edit(), onselect: () => edit(o) }]
				: []}
			remove={{
				run: () => reopen(o.source_id),
				label: m.spaces_reopen(),
				hint: m.spaces_reopen_hint()
			}}
		/>
	{/if}
{/snippet}

<FormDialog
	bind:open={() => space !== null, (o) => !o && (space = null)}
	wide
	title={space?.name ?? ''}
	description={m.spaces_calendar_description({ days: DAYS })}
	submitLabel={editing ? m.save() : m.spaces_close()}
	onsubmit={close}
>
	{#if error}<ErrorAlert message={error} />{/if}
	<DataTable
		rows={occupations}
		key={(o) => o.source_id}
		label={m.spaces_title()}
		{columns}
		{menu}
		empty={{ title: m.spaces_free() }}
	/>
	<Separator />
	<h3 class="font-medium">{editing ? m.spaces_closure_edit() : m.spaces_close()}</h3>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="closure-from">{m.spaces_close_from()}</Field.FieldLabel>
				<DateTimePicker id="closure-from" required bind:value={closure.starts_at} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="closure-to">{m.spaces_close_to()}</Field.FieldLabel>
				<DateTimePicker id="closure-to" required bind:value={closure.ends_at} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="closure-reason">{m.spaces_close_reason()}</Field.FieldLabel>
			<Input id="closure-reason" required bind:value={closure.reason} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
