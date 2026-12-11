<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Festività e chiusure dell'ente: le lezioni in quei giorni diventano «Festività» da sole, e
	 * restano modificabili nel registro.
	 */
	const now = new Date().getFullYear();
	let year = $state(String(now));
	let list = $state<Schemas['Holiday'][]>([]);
	let error = $state<string | null>(null);
	let open = $state(false);
	let form = $state({ from: '', to: '', name: '' });

	async function load() {
		try {
			list = await api<Schemas['Holiday'][]>(`/holidays?year=${year}`);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	$effect(() => {
		void year;
		load();
	});

	async function act(run: () => Promise<unknown>) {
		error = null;
		try {
			await run();
			await load();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const national = () =>
		act(() =>
			api('/holidays/national', {
				method: 'POST',
				body: { year: Number(year) } satisfies Schemas['NationalInput']
			})
		);
	async function save() {
		await api('/holidays', {
			method: 'POST',
			body: {
				starts_on: form.from,
				ends_on: form.to || null,
				name: form.name
			} satisfies Schemas['HolidayInput']
		});
		await load();
	}

	const day = (d: string) =>
		new Date(`${d}T12:00:00`).toLocaleDateString(getLocale(), {
			weekday: 'short',
			day: 'numeric',
			month: 'short'
		});

	type H = Schemas['Holiday'];
	const columns: Column<H>[] = [
		{ label: m.holidays_col_period(), cell: periodCell, primary: true },
		{ label: m.holidays_name(), cell: nameCell },
		{ label: m.holidays_col_lessons(), cell: lessonsCell, end: true, has: (h) => !!h.lessons }
	];
</script>

{#snippet periodCell(h: H)}
	<span class="tabular-nums">
		{h.starts_on === h.ends_on ? day(h.starts_on) : `${day(h.starts_on)} – ${day(h.ends_on)}`}
	</span>
{/snippet}
{#snippet nameCell(h: H)}{h.name}{/snippet}
{#snippet lessonsCell(h: H)}
	{#if h.lessons}<Badge variant="secondary">{m.holidays_lessons({ count: h.lessons })}</Badge
		>{:else}—{/if}
{/snippet}
{#snippet menu(h: H)}
	<RowMenu name={h.name} remove={{ run: () => api(`/holidays/${h.id}`, { method: 'DELETE' }) }} />
{/snippet}

<PageSection title={m.holidays_title()}>
	{#snippet description()}{m.holidays_hint()}{/snippet}
	{#snippet action()}
		<Choice
			class="w-fit"
			aria-label={m.holidays_year()}
			items={[now - 1, now, now + 1].map((y) => ({ value: String(y), label: String(y) }))}
			bind:value={year}
		/>
		<Button
			size="sm"
			variant="outline"
			onclick={() => ((form = { from: `${year}-12-23`, to: '', name: '' }), (open = true))}
		>
			<PlusIcon data-icon="inline-start" />
			{m.holidays_new()}
		</Button>
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	{#if list.length}
		<DataTable
			rows={list}
			key={(h) => h.id}
			name={(h) => h.name}
			label={m.holidays_title()}
			{columns}
			{menu}
		/>
	{:else}
		<p class="text-sm text-muted-foreground">{m.holidays_empty()}</p>
	{/if}
	<div class="flex flex-wrap items-center gap-2">
		<Button variant="outline" onclick={national}>{m.holidays_national({ year })}</Button>
	</div>
</PageSection>

<FormDialog bind:open title={m.holidays_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="hol-name">{m.holidays_name()}</Field.FieldLabel>
			<Input id="hol-name" required maxlength={120} bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="hol-from">{m.holidays_from()}</Field.FieldLabel>
				<DatePicker id="hol-from" required bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="hol-to">{m.holidays_to()}</Field.FieldLabel>
				<DatePicker id="hol-to" min={form.from} bind:value={form.to} />
				<Field.FieldDescription>{m.holidays_to_hint()}</Field.FieldDescription>
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
